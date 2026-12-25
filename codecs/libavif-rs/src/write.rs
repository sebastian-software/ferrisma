// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/write.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::avif::{
    avifAreGridDimensionsValid, avifCodecCreate, avifCodecDestroy, avifCodecName,
    avifCodecSpecificOptionsClear, avifCodecSpecificOptionsCreate, avifCodecSpecificOptionsDestroy,
    avifCodecSpecificOptionsSet, avifCodecTypeFromChoice, avifCropRectFromCleanApertureBox,
    avifImageAllocatePlanes, avifImageCopy, avifImageCreate, avifImageCreateEmpty,
    avifImageDestroy, avifImageIsOpaque, avifImagePlane, avifImagePlaneHeight,
    avifImagePlaneRowBytes, avifImagePlaneWidth, avifImageUsesU16, avifIsAlpha,
};
use crate::diag::{avifDiagnosticsClearError, avifDiagnosticsPrintf};
use crate::exif::avifGetExifTiffHeaderOffset;
use crate::gainmap::{
    avifGainMapValidateMetadata, avifSameGainMapAltMetadata, avifSameGainMapMetadata,
};
use crate::mem::{avifAlloc, avifFree};
use crate::obu::avifSequenceHeaderParse;
use crate::rawdata::{avifRWDataFree, avifRWDataRealloc, avifRWDataSet};
use crate::sampletransform::{avifImageApplyOperations, avifSampleTransformRecipeToExpression};
use crate::stream::{
    avifRWStreamFinishBox, avifRWStreamFinishWrite, avifRWStreamOffset, avifRWStreamSetOffset,
    avifRWStreamStart, avifRWStreamWrite, avifRWStreamWriteBits, avifRWStreamWriteBox,
    avifRWStreamWriteChars, avifRWStreamWriteFullBox, avifRWStreamWriteU16, avifRWStreamWriteU32,
    avifRWStreamWriteU64, avifRWStreamWriteU8, avifRWStreamWriteZeros,
};
use crate::types::*;
use crate::utils::{avifArrayCreate, avifArrayDestroy, avifArrayPop, avifArrayPush, avifHTONL};
use libc::{memcmp, memcpy, memset, strlen};

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifEncoderData {
    pub items: avifEncoderItemArray,
    pub frames: avifEncoderFrameArray,
    pub quality: i32,
    pub qualityAlpha: i32,
    pub qualityGainMap: i32,
    pub tileRowsLog2: i32,
    pub tileColsLog2: i32,
    pub lastEncoder: avifEncoder,
    pub lastQuality: i32,
    pub lastQualityAlpha: i32,
    pub lastTileRowsLog2: i32,
    pub lastTileColsLog2: i32,
    pub imageMetadata: *mut avifImage,
    pub altImageMetadata: *mut avifImage,
    pub lastItemID: u32,
    pub primaryItemID: u32,
    pub alternativeItemIDs: avifEncoderItemIdArray,
    pub singleImage: avifBool,
    pub alphaPresent: avifBool,
    pub gainMapSizeBytes: usize,
    pub imageItemType: *const core::ffi::c_char,
    pub configPropName: *const core::ffi::c_char,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifEncoderItemIdArray {
    pub itemID: *mut u32,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifEncoderFrameArray {
    pub frame: *mut avifEncoderFrame,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifEncoderFrame {
    pub durationInTimescales: u64,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifEncoderItemArray {
    pub item: *mut avifEncoderItem,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifEncoderItem {
    pub id: u32,
    pub type_0: [u8; 4],
    pub codec: *mut avifCodec,
    pub encodeOutput: *mut avifCodecEncodeOutput,
    pub metadataPayload: avifRWData,
    pub av1C: avifCodecConfigurationBox,
    pub cellIndex: u32,
    pub itemCategory: avifItemCategory,
    pub hiddenImage: avifBool,
    pub infeName: *const core::ffi::c_char,
    pub infeNameSize: usize,
    pub infeContentType: *const core::ffi::c_char,
    pub infeContentTypeSize: usize,
    pub mdatFixups: avifOffsetFixupArray,
    pub irefToID: u32,
    pub irefType: *const core::ffi::c_char,
    pub gridCols: u32,
    pub gridRows: u32,
    pub gridWidth: u32,
    pub gridHeight: u32,
    pub extraLayerCount: u32,
    pub dimgFromID: u32,
    pub associations: avifItemPropertyAssociationArray,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifItemPropertyAssociationArray {
    pub association: *mut avifItemPropertyAssociation,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifItemPropertyAssociation {
    pub property_index: u8,
    pub essential: avifBool,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifOffsetFixupArray {
    pub fixup: *mut avifOffsetFixup,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifOffsetFixup {
    pub offset: usize,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifItemPropertyDedup {
    pub properties: avifItemPropertyArray,
    pub s: avifRWStream,
    pub buffer: avifRWData,
    pub nextIndex: u8,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifItemPropertyArray {
    pub property: *mut avifItemProperty,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifItemProperty {
    pub index: u8,
    pub offset: usize,
    pub size: usize,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifEncoderItemReferenceArray {
    pub ref_0: *mut avifEncoderItemReference,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}
pub type avifEncoderItemReference = *mut avifEncoderItem;
static mut alphaURN: [core::ffi::c_char; 44] = AVIF_URN_ALPHA0;
static mut alphaURNSize: usize = unsafe { size_of::<[core::ffi::c_char; 44]>() as usize };
static mut xmpContentType: [core::ffi::c_char; 20] = AVIF_CONTENT_TYPE_XMP;
static mut xmpContentTypeSize: usize = unsafe { size_of::<[core::ffi::c_char; 20]>() as usize };
unsafe extern "C" fn floorLog2(mut n: u32) -> i32 {
    let mut count: i32 = 0;
    while n != 0 {
        count += 1;
        n >>= 1;
    }
    count - 1
}
unsafe extern "C" fn splitTilesLog2(
    dim1: u32,
    dim2: u32,
    tilesLog2: i32,
    tileDim1Log2: *mut i32,
    tileDim2Log2: *mut i32,
) {
    let ratio: u32 = dim1.wrapping_div(dim2);
    let diffLog2: i32 = floorLog2(ratio);
    let mut subtract: i32 = tilesLog2 - diffLog2;
    if subtract < 0 {
        subtract = 0;
    }
    *tileDim2Log2 = subtract / 2;
    *tileDim1Log2 = tilesLog2 - *tileDim2Log2;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifSetTileConfiguration"
)]
pub unsafe extern "C" fn avifSetTileConfiguration(
    threads: i32,
    width: u32,
    height: u32,
    tileRowsLog2: *mut i32,
    tileColsLog2: *mut i32,
) {
    *tileRowsLog2 = 0;
    *tileColsLog2 = 0;
    if threads > 1 {
        let kMinTileArea: u32 = (512 * 512);
        let kMaxTiles: u32 = 32;
        let imageArea: u64 = (width as u64).wrapping_mul(height as u64);
        let mut tiles: u32 = imageArea
            .wrapping_add(kMinTileArea as u64)
            .wrapping_sub(1)
            .wrapping_div(kMinTileArea as u64) as u32;
        if tiles > kMaxTiles {
            tiles = kMaxTiles;
        }
        if tiles > threads as u32 {
            tiles = threads as u32;
        }
        let tilesLog2: i32 = floorLog2(tiles);
        if width >= height {
            splitTilesLog2(width, height, tilesLog2, tileColsLog2, tileRowsLog2);
        } else {
            splitTilesLog2(height, width, tilesLog2, tileRowsLog2, tileColsLog2);
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifCodecEncodeOutputCreate"
)]
pub unsafe extern "C" fn avifCodecEncodeOutputCreate() -> *mut avifCodecEncodeOutput {
    let encodeOutput: *mut avifCodecEncodeOutput =
        avifAlloc(size_of::<avifCodecEncodeOutput>()) as *mut avifCodecEncodeOutput;
    if encodeOutput.is_null() {
        return core::ptr::null_mut();
    }
    memset(
        encodeOutput as *mut core::ffi::c_void,
        0,
        size_of::<avifCodecEncodeOutput>(),
    );
    if avifArrayCreate(
        &mut (*encodeOutput).samples as *mut avifEncodeSampleArray as *mut core::ffi::c_void,
        size_of::<avifEncodeSample>() as u32,
        1,
    ) == 0
    {
        avifCodecEncodeOutputDestroy(encodeOutput);
        return core::ptr::null_mut();
    }
    encodeOutput
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifCodecEncodeOutputAddSample"
)]
pub unsafe extern "C" fn avifCodecEncodeOutputAddSample(
    encodeOutput: *mut avifCodecEncodeOutput,
    data: *const u8,
    len: usize,
    sync: avifBool,
) -> avifResult {
    let sample: *mut avifEncodeSample = avifArrayPush(
        &mut (*encodeOutput).samples as *mut avifEncodeSampleArray as *mut core::ffi::c_void,
    ) as *mut avifEncodeSample;
    if sample.is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    let result: avifResult = avifRWDataSet(&mut (*sample).data, data, len);
    if result != AVIF_RESULT_OK {
        avifArrayPop(
            &mut (*encodeOutput).samples as *mut avifEncodeSampleArray as *mut core::ffi::c_void,
        );
        return result;
    }
    (*sample).sync = sync;
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifCodecEncodeOutputDestroy"
)]
pub unsafe extern "C" fn avifCodecEncodeOutputDestroy(encodeOutput: *mut avifCodecEncodeOutput) {
    let mut sampleIndex: u32 = 0;
    while sampleIndex < (*encodeOutput).samples.count {
        avifRWDataFree(&mut (*(*encodeOutput).samples.sample.offset(sampleIndex as isize)).data);
        sampleIndex = sampleIndex.wrapping_add(1);
    }
    avifArrayDestroy(
        &mut (*encodeOutput).samples as *mut avifEncodeSampleArray as *mut core::ffi::c_void,
    );
    avifFree(encodeOutput as *mut core::ffi::c_void);
}
unsafe extern "C" fn avifEncoderDataCreate() -> *mut avifEncoderData {
    let data: *mut avifEncoderData =
        avifAlloc(size_of::<avifEncoderData>()) as *mut avifEncoderData;
    if data.is_null() {
        return core::ptr::null_mut();
    }
    memset(
        data as *mut core::ffi::c_void,
        0,
        size_of::<avifEncoderData>(),
    );
    (*data).imageMetadata = avifImageCreateEmpty();
    if !(*data).imageMetadata.is_null() {
        (*data).altImageMetadata = avifImageCreateEmpty();
        if !(*data).altImageMetadata.is_null() {
            if (avifArrayCreate(
                &mut (*data).items as *mut avifEncoderItemArray as *mut core::ffi::c_void,
                size_of::<avifEncoderItem>() as u32,
                8,
            ) != 0)
            {
                if (avifArrayCreate(
                    &mut (*data).frames as *mut avifEncoderFrameArray as *mut core::ffi::c_void,
                    size_of::<avifEncoderFrame>() as u32,
                    1,
                ) != 0)
                {
                    if (avifArrayCreate(
                        &mut (*data).alternativeItemIDs as *mut avifEncoderItemIdArray
                            as *mut core::ffi::c_void,
                        size_of::<u32>() as u32,
                        1,
                    ) != 0)
                    {
                        return data;
                    }
                }
            }
        }
    }
    avifEncoderDataDestroy(data);
    core::ptr::null_mut()
}
unsafe extern "C" fn avifEncoderDataCreateItem(
    data: *mut avifEncoderData,
    type_0: *const core::ffi::c_char,
    infeName: *const core::ffi::c_char,
    infeNameSize: usize,
    cellIndex: u32,
    itemPtr: *mut *mut avifEncoderItem,
) -> avifResult {
    if ((*data).lastItemID == 4294967295) {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    let item: *mut avifEncoderItem =
        avifArrayPush(&mut (*data).items as *mut avifEncoderItemArray as *mut core::ffi::c_void)
            as *mut avifEncoderItem;
    if item.is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    (*data).lastItemID = (*data).lastItemID.wrapping_add(1);
    (*item).id = (*data).lastItemID;
    memcpy(
        (*item).type_0.as_mut_ptr() as *mut core::ffi::c_void,
        type_0 as *const core::ffi::c_void,
        size_of::<[u8; 4]>(),
    );
    (*item).infeName = infeName;
    (*item).infeNameSize = infeNameSize;
    (*item).encodeOutput = avifCodecEncodeOutputCreate();
    if !(*item).encodeOutput.is_null() {
        (*item).cellIndex = cellIndex;
        if (avifArrayCreate(
            &mut (*item).mdatFixups as *mut avifOffsetFixupArray as *mut core::ffi::c_void,
            size_of::<avifOffsetFixup>() as u32,
            4,
        ) != 0)
        {
            if (avifArrayCreate(
                &mut (*item).associations as *mut avifItemPropertyAssociationArray
                    as *mut core::ffi::c_void,
                size_of::<avifItemPropertyAssociation>() as u32,
                4,
            ) != 0)
            {
                *itemPtr = item;
                return AVIF_RESULT_OK;
            }
        }
    }
    if !(*item).encodeOutput.is_null() {
        avifCodecEncodeOutputDestroy((*item).encodeOutput);
    }
    avifArrayDestroy(
        &mut (*item).mdatFixups as *mut avifOffsetFixupArray as *mut core::ffi::c_void,
    );
    (*data).lastItemID = (*data).lastItemID.wrapping_sub(1);
    avifArrayPop(&mut (*data).items as *mut avifEncoderItemArray as *mut core::ffi::c_void);
    AVIF_RESULT_OUT_OF_MEMORY
}
unsafe extern "C" fn avifEncoderDataFindItemByID(
    data: *mut avifEncoderData,
    id: u32,
) -> *mut avifEncoderItem {
    let mut itemIndex: u32 = 0;
    while itemIndex < (*data).items.count {
        let item: *mut avifEncoderItem = (*data).items.item.offset(itemIndex as isize);
        if (*item).id == id {
            return item;
        }
        itemIndex = itemIndex.wrapping_add(1);
    }
    core::ptr::null_mut()
}
unsafe extern "C" fn avifEncoderDataDestroy(data: *mut avifEncoderData) {
    let mut i: u32 = 0;
    while i < (*data).items.count {
        let item: *mut avifEncoderItem = (*data).items.item.offset(i as isize);
        if !(*item).codec.is_null() {
            avifCodecDestroy((*item).codec);
        }
        avifCodecEncodeOutputDestroy((*item).encodeOutput);
        avifRWDataFree(&mut (*item).metadataPayload);
        avifArrayDestroy(
            &mut (*item).mdatFixups as *mut avifOffsetFixupArray as *mut core::ffi::c_void,
        );
        avifArrayDestroy(
            &mut (*item).associations as *mut avifItemPropertyAssociationArray
                as *mut core::ffi::c_void,
        );
        i = i.wrapping_add(1);
    }
    if !(*data).imageMetadata.is_null() {
        avifImageDestroy((*data).imageMetadata);
    }
    if !(*data).altImageMetadata.is_null() {
        avifImageDestroy((*data).altImageMetadata);
    }
    avifArrayDestroy(&mut (*data).items as *mut avifEncoderItemArray as *mut core::ffi::c_void);
    avifArrayDestroy(&mut (*data).frames as *mut avifEncoderFrameArray as *mut core::ffi::c_void);
    avifArrayDestroy(
        &mut (*data).alternativeItemIDs as *mut avifEncoderItemIdArray as *mut core::ffi::c_void,
    );
    avifFree(data as *mut core::ffi::c_void);
}
unsafe extern "C" fn avifEncoderItemAddMdatFixup(
    item: *mut avifEncoderItem,
    s: *const avifRWStream,
) -> avifResult {
    let fixup: *mut avifOffsetFixup = avifArrayPush(
        &mut (*item).mdatFixups as *mut avifOffsetFixupArray as *mut core::ffi::c_void,
    ) as *mut avifOffsetFixup;
    if fixup.is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    (*fixup).offset = avifRWStreamOffset(s);
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifItemPropertyDedupCreate() -> *mut avifItemPropertyDedup {
    let dedup: *mut avifItemPropertyDedup =
        avifAlloc(size_of::<avifItemPropertyDedup>()) as *mut avifItemPropertyDedup;
    if dedup.is_null() {
        return core::ptr::null_mut();
    }
    memset(
        dedup as *mut core::ffi::c_void,
        0,
        size_of::<avifItemPropertyDedup>(),
    );
    if avifArrayCreate(
        &mut (*dedup).properties as *mut avifItemPropertyArray as *mut core::ffi::c_void,
        size_of::<avifItemProperty>() as u32,
        8,
    ) == 0
    {
        avifFree(dedup as *mut core::ffi::c_void);
        return core::ptr::null_mut();
    }
    if avifRWDataRealloc(&mut (*dedup).buffer, 2048) != AVIF_RESULT_OK {
        avifArrayDestroy(
            &mut (*dedup).properties as *mut avifItemPropertyArray as *mut core::ffi::c_void,
        );
        avifFree(dedup as *mut core::ffi::c_void);
        return core::ptr::null_mut();
    }
    dedup
}
unsafe extern "C" fn avifItemPropertyDedupDestroy(dedup: *mut avifItemPropertyDedup) {
    avifArrayDestroy(
        &mut (*dedup).properties as *mut avifItemPropertyArray as *mut core::ffi::c_void,
    );
    avifRWDataFree(&mut (*dedup).buffer);
    avifFree(dedup as *mut core::ffi::c_void);
}
unsafe extern "C" fn avifItemPropertyDedupStart(dedup: *mut avifItemPropertyDedup) {
    avifRWStreamStart(&mut (*dedup).s, &mut (*dedup).buffer);
}
unsafe extern "C" fn avifItemPropertyDedupFinish(
    dedup: *mut avifItemPropertyDedup,
    outputStream: *mut avifRWStream,
    associations: *mut avifItemPropertyAssociationArray,
    essential: avifBool,
) -> avifResult {
    let mut propertyIndex: u8 = 0;
    let newPropertySize: usize = avifRWStreamOffset(&(*dedup).s);
    let mut i: usize = 0;
    while i < (*dedup).properties.count as usize {
        let property: *mut avifItemProperty = (*dedup).properties.property.add(i);
        if (*property).size == newPropertySize
            && memcmp(
                (*(*outputStream).raw).data.add((*property).offset) as *const core::ffi::c_void,
                (*dedup).buffer.data as *const core::ffi::c_void,
                newPropertySize,
            ) == 0
        {
            propertyIndex = (*property).index;
            if (propertyIndex as i32 == 0) {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            break;
        } else {
            i = i.wrapping_add(1);
        }
    }
    if propertyIndex as i32 == 0 {
        let property_0: *mut avifItemProperty = avifArrayPush(
            &mut (*dedup).properties as *mut avifItemPropertyArray as *mut core::ffi::c_void,
        ) as *mut avifItemProperty;
        if property_0.is_null() {
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        if (((*dedup).nextIndex as i32) >= ((1) << 7) - 1) {
            return AVIF_RESULT_INVALID_ARGUMENT;
        }
        (*dedup).nextIndex = (*dedup).nextIndex.wrapping_add(1);
        (*property_0).index = (*dedup).nextIndex;
        (*property_0).size = newPropertySize;
        (*property_0).offset = avifRWStreamOffset(outputStream);
        let result__: avifResult = avifRWStreamWrite(
            outputStream,
            (*dedup).buffer.data as *const core::ffi::c_void,
            newPropertySize,
        );
        if result__ != AVIF_RESULT_OK {
            return result__;
        }
        propertyIndex = (*property_0).index;
    }
    let association: *mut avifItemPropertyAssociation =
        avifArrayPush(associations as *mut core::ffi::c_void) as *mut avifItemPropertyAssociation;
    if association.is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    (*association).property_index = propertyIndex;
    (*association).essential = essential;
    AVIF_RESULT_OK
}
static mut noScaling: avifScalingMode = avifScalingMode {
    horizontal: avifFraction { n: 1, d: 1 },
    vertical: avifFraction { n: 1, d: 1 },
};
unsafe extern "C" fn avifEncoderSizeIsSet(encoder: *const avifEncoder) -> avifBool {
    ((*encoder).width != 0 || (*encoder).height != 0) as i32
}
unsafe extern "C" fn avifScalingModeIsNoScaling(scalingMode: *const avifScalingMode) -> avifBool {
    ((*scalingMode).horizontal.n == (*scalingMode).horizontal.d
        && (*scalingMode).vertical.n == (*scalingMode).vertical.d) as i32
}
unsafe extern "C" fn avifImageHasEquivalentTransformProperties(
    lhs: *const avifImage,
    rhs: *const avifImage,
) -> avifBool {
    let lhsTransformFlags: u32 = (*lhs).transformFlags
        & (AVIF_TRANSFORM_PASP as i32
            | AVIF_TRANSFORM_CLAP as i32
            | AVIF_TRANSFORM_IROT as i32
            | AVIF_TRANSFORM_IMIR as i32) as u32;
    let rhsTransformFlags: u32 = (*rhs).transformFlags
        & (AVIF_TRANSFORM_PASP as i32
            | AVIF_TRANSFORM_CLAP as i32
            | AVIF_TRANSFORM_IROT as i32
            | AVIF_TRANSFORM_IMIR as i32) as u32;
    if lhsTransformFlags != rhsTransformFlags {
        return AVIF_FALSE;
    }
    if lhsTransformFlags & AVIF_TRANSFORM_PASP != 0
        && ((*lhs).pasp.hSpacing != (*rhs).pasp.hSpacing
            || (*lhs).pasp.vSpacing != (*rhs).pasp.vSpacing)
    {
        return AVIF_FALSE;
    }
    if lhsTransformFlags & AVIF_TRANSFORM_CLAP != 0
        && ((*lhs).clap.widthN != (*rhs).clap.widthN
            || (*lhs).clap.widthD != (*rhs).clap.widthD
            || (*lhs).clap.heightN != (*rhs).clap.heightN
            || (*lhs).clap.heightD != (*rhs).clap.heightD
            || (*lhs).clap.horizOffN != (*rhs).clap.horizOffN
            || (*lhs).clap.horizOffD != (*rhs).clap.horizOffD
            || (*lhs).clap.vertOffN != (*rhs).clap.vertOffN
            || (*lhs).clap.vertOffD != (*rhs).clap.vertOffD)
    {
        return AVIF_FALSE;
    }
    if lhsTransformFlags & AVIF_TRANSFORM_IROT != 0
        && (*lhs).irot.angle as i32 != (*rhs).irot.angle as i32
    {
        return AVIF_FALSE;
    }
    if lhsTransformFlags & AVIF_TRANSFORM_IMIR != 0
        && (*lhs).imir.axis as i32 != (*rhs).imir.axis as i32
    {
        return AVIF_FALSE;
    }
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifEncoderCreate")]
pub unsafe extern "C" fn avifEncoderCreate() -> *mut avifEncoder {
    let encoder: *mut avifEncoder = avifAlloc(size_of::<avifEncoder>()) as *mut avifEncoder;
    if encoder.is_null() {
        return core::ptr::null_mut();
    }
    memset(
        encoder as *mut core::ffi::c_void,
        0,
        size_of::<avifEncoder>(),
    );
    (*encoder).codecChoice = AVIF_CODEC_CHOICE_AUTO;
    (*encoder).maxThreads = 1;
    (*encoder).speed = AVIF_SPEED_DEFAULT;
    (*encoder).keyframeInterval = 0;
    (*encoder).timescale = 1;
    (*encoder).repetitionCount = AVIF_REPETITION_COUNT_INFINITE;
    (*encoder).quality = AVIF_QUALITY_DEFAULT;
    (*encoder).qualityAlpha = AVIF_QUALITY_DEFAULT;
    (*encoder).qualityGainMap = AVIF_QUALITY_DEFAULT;
    (*encoder).minQuantizer = AVIF_QUANTIZER_BEST_QUALITY;
    (*encoder).maxQuantizer = AVIF_QUANTIZER_WORST_QUALITY;
    (*encoder).minQuantizerAlpha = AVIF_QUANTIZER_BEST_QUALITY;
    (*encoder).maxQuantizerAlpha = AVIF_QUANTIZER_WORST_QUALITY;
    (*encoder).tileRowsLog2 = 0;
    (*encoder).tileColsLog2 = 0;
    (*encoder).autoTiling = AVIF_FALSE;
    (*encoder).scalingMode = noScaling;
    (*encoder).data = avifEncoderDataCreate() as *mut avifEncoderData;
    (*encoder).csOptions = avifCodecSpecificOptionsCreate() as *mut avifCodecSpecificOptions;
    if (*encoder).data.is_null() || (*encoder).csOptions.is_null() {
        avifEncoderDestroy(encoder);
        return core::ptr::null_mut();
    }
    (*encoder).headerFormat = AVIF_HEADER_DEFAULT as i32 as avifHeaderFormatFlags;
    (*encoder).creationTime = 0;
    (*encoder).modificationTime = 0;
    (*encoder).sampleTransformRecipe = AVIF_SAMPLE_TRANSFORM_NONE;
    (*encoder).width = 0;
    (*encoder).height = 0;
    encoder
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifEncoderDestroy")]
pub unsafe extern "C" fn avifEncoderDestroy(encoder: *mut avifEncoder) {
    if !(*encoder).csOptions.is_null() {
        avifCodecSpecificOptionsDestroy((*encoder).csOptions as *mut avifCodecSpecificOptions);
    }
    if !(*encoder).data.is_null() {
        avifEncoderDataDestroy((*encoder).data as *mut avifEncoderData);
    }
    avifFree(encoder as *mut core::ffi::c_void);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifEncoderSetCodecSpecificOption"
)]
pub unsafe extern "C" fn avifEncoderSetCodecSpecificOption(
    encoder: *mut avifEncoder,
    key: *const core::ffi::c_char,
    value: *const core::ffi::c_char,
) -> avifResult {
    avifCodecSpecificOptionsSet(
        (*encoder).csOptions as *mut avifCodecSpecificOptions,
        key,
        value,
    )
}
unsafe extern "C" fn avifEncoderBackupSettings(encoder: *mut avifEncoder) {
    let lastEncoder: *mut avifEncoder = &mut (*(*encoder).data).lastEncoder;
    (*lastEncoder).data = (*encoder).data;
    (*lastEncoder).codecChoice = (*encoder).codecChoice;
    (*lastEncoder).maxThreads = (*encoder).maxThreads;
    (*lastEncoder).speed = (*encoder).speed;
    (*lastEncoder).keyframeInterval = (*encoder).keyframeInterval;
    (*lastEncoder).timescale = (*encoder).timescale;
    (*lastEncoder).repetitionCount = (*encoder).repetitionCount;
    (*lastEncoder).extraLayerCount = (*encoder).extraLayerCount;
    (*lastEncoder).minQuantizer = (*encoder).minQuantizer;
    (*lastEncoder).maxQuantizer = (*encoder).maxQuantizer;
    (*lastEncoder).minQuantizerAlpha = (*encoder).minQuantizerAlpha;
    (*lastEncoder).maxQuantizerAlpha = (*encoder).maxQuantizerAlpha;
    (*(*encoder).data).lastQuality = (*(*encoder).data).quality;
    (*(*encoder).data).lastQualityAlpha = (*(*encoder).data).qualityAlpha;
    (*(*encoder).data).lastTileRowsLog2 = (*(*encoder).data).tileRowsLog2;
    (*(*encoder).data).lastTileColsLog2 = (*(*encoder).data).tileColsLog2;
    (*lastEncoder).scalingMode = (*encoder).scalingMode;
    (*lastEncoder).sampleTransformRecipe = (*encoder).sampleTransformRecipe;
    (*lastEncoder).width = (*encoder).width;
    (*lastEncoder).height = (*encoder).height;
}
unsafe extern "C" fn avifEncoderDetectChanges(
    encoder: *const avifEncoder,
    encoderChanges: *mut avifEncoderChanges,
) -> avifBool {
    let lastEncoder: *const avifEncoder = &mut (*(*encoder).data).lastEncoder;
    *encoderChanges = 0;
    if (*lastEncoder).data.is_null() {
        return AVIF_TRUE;
    }
    if (*lastEncoder).codecChoice != (*encoder).codecChoice
        || (*lastEncoder).maxThreads != (*encoder).maxThreads
        || (*lastEncoder).speed != (*encoder).speed
        || (*lastEncoder).keyframeInterval != (*encoder).keyframeInterval
        || (*lastEncoder).timescale != (*encoder).timescale
        || (*lastEncoder).repetitionCount != (*encoder).repetitionCount
        || (*lastEncoder).extraLayerCount != (*encoder).extraLayerCount
        || (*lastEncoder).width != (*encoder).width
        || (*lastEncoder).height != (*encoder).height
    {
        return AVIF_FALSE;
    }
    if (*(*encoder).data).lastQuality != (*(*encoder).data).quality {
        *encoderChanges |= AVIF_ENCODER_CHANGE_QUALITY as i32;
    }
    if (*(*encoder).data).lastQualityAlpha != (*(*encoder).data).qualityAlpha {
        *encoderChanges |= AVIF_ENCODER_CHANGE_QUALITY_ALPHA as i32;
    }
    if (*lastEncoder).minQuantizer != (*encoder).minQuantizer {
        *encoderChanges |= AVIF_ENCODER_CHANGE_MIN_QUANTIZER as i32;
    }
    if (*lastEncoder).maxQuantizer != (*encoder).maxQuantizer {
        *encoderChanges |= AVIF_ENCODER_CHANGE_MAX_QUANTIZER as i32;
    }
    if (*lastEncoder).minQuantizerAlpha != (*encoder).minQuantizerAlpha {
        *encoderChanges |= AVIF_ENCODER_CHANGE_MIN_QUANTIZER_ALPHA as i32;
    }
    if (*lastEncoder).maxQuantizerAlpha != (*encoder).maxQuantizerAlpha {
        *encoderChanges |= AVIF_ENCODER_CHANGE_MAX_QUANTIZER_ALPHA as i32;
    }
    if (*(*encoder).data).lastTileRowsLog2 != (*(*encoder).data).tileRowsLog2 {
        *encoderChanges |= AVIF_ENCODER_CHANGE_TILE_ROWS_LOG2 as i32;
    }
    if (*(*encoder).data).lastTileColsLog2 != (*(*encoder).data).tileColsLog2 {
        *encoderChanges |= AVIF_ENCODER_CHANGE_TILE_COLS_LOG2 as i32;
    }
    if memcmp(
        &(*lastEncoder).scalingMode as *const avifScalingMode as *const core::ffi::c_void,
        &(*encoder).scalingMode as *const avifScalingMode as *const core::ffi::c_void,
        size_of::<avifScalingMode>(),
    ) != 0
    {
        *encoderChanges |= AVIF_ENCODER_CHANGE_SCALING_MODE as i32;
    }
    if (*(*encoder).csOptions).count > 0 {
        *encoderChanges |= AVIF_ENCODER_CHANGE_CODEC_SPECIFIC as i32;
    }
    if (*lastEncoder).sampleTransformRecipe != (*encoder).sampleTransformRecipe {
        return AVIF_FALSE;
    }
    AVIF_TRUE
}
unsafe extern "C" fn avifEncoderWriteNclxProperty(
    dedupStream: *mut avifRWStream,
    outputStream: *mut avifRWStream,
    imageMetadata: *const avifImage,
    associations: *mut avifItemPropertyAssociationArray,
    dedup: *mut avifItemPropertyDedup,
) -> avifResult {
    if !dedup.is_null() {
        avifItemPropertyDedupStart(dedup);
    }
    let mut colr: avifBoxMarker = 0;
    let result__: avifResult = avifRWStreamWriteBox(dedupStream, c"colr".as_ptr(), 0, &mut colr);
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    let result___0: avifResult = avifRWStreamWriteChars(dedupStream, c"nclx".as_ptr(), 4);
    if result___0 != AVIF_RESULT_OK {
        return result___0;
    }
    let result___1: avifResult = avifRWStreamWriteU16(dedupStream, (*imageMetadata).colorPrimaries);
    if result___1 != AVIF_RESULT_OK {
        return result___1;
    }
    let result___2: avifResult =
        avifRWStreamWriteU16(dedupStream, (*imageMetadata).transferCharacteristics);
    if result___2 != AVIF_RESULT_OK {
        return result___2;
    }
    let result___3: avifResult =
        avifRWStreamWriteU16(dedupStream, (*imageMetadata).matrixCoefficients);
    if result___3 != AVIF_RESULT_OK {
        return result___3;
    }
    let result___4: avifResult = avifRWStreamWriteBits(
        dedupStream,
        (if (*imageMetadata).yuvRange == AVIF_RANGE_FULL {
            1
        } else {
            0
        }) as u32,
        1,
    ) as avifResult;
    if result___4 != AVIF_RESULT_OK {
        return result___4;
    }
    let result___5: avifResult = avifRWStreamWriteBits(dedupStream, 0, 7);
    if result___5 != AVIF_RESULT_OK {
        return result___5;
    }
    let result___6: avifResult = avifRWStreamFinishBox(dedupStream, colr);
    if result___6 != AVIF_RESULT_OK {
        return result___6;
    }
    if !dedup.is_null() {
        let result___7: avifResult =
            avifItemPropertyDedupFinish(dedup, outputStream, associations, 0);
        if result___7 != AVIF_RESULT_OK {
            return result___7;
        }
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifEncoderWriteColorProperties(
    outputStream: *mut avifRWStream,
    imageMetadata: *const avifImage,
    associations: *mut avifItemPropertyAssociationArray,
    dedup: *mut avifItemPropertyDedup,
) -> avifResult {
    let mut dedupStream: *mut avifRWStream = outputStream;
    if !dedup.is_null() {
        if associations.is_null() {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        dedupStream = &mut (*dedup).s;
    }
    if (*imageMetadata).icc.size > 0 {
        if !dedup.is_null() {
            avifItemPropertyDedupStart(dedup);
        }
        let mut colr: avifBoxMarker = 0;
        let result__: avifResult =
            avifRWStreamWriteBox(dedupStream, c"colr".as_ptr(), 0, &mut colr);
        if result__ != AVIF_RESULT_OK {
            return result__;
        }
        let result___0: avifResult = avifRWStreamWriteChars(dedupStream, c"prof".as_ptr(), 4);
        if result___0 != AVIF_RESULT_OK {
            return result___0;
        }
        let result___1: avifResult = avifRWStreamWrite(
            dedupStream,
            (*imageMetadata).icc.data as *const core::ffi::c_void,
            (*imageMetadata).icc.size,
        );
        if result___1 != AVIF_RESULT_OK {
            return result___1;
        }
        let result___2: avifResult = avifRWStreamFinishBox(dedupStream, colr);
        if result___2 != AVIF_RESULT_OK {
            return result___2;
        }
        if !dedup.is_null() {
            let result___3: avifResult =
                avifItemPropertyDedupFinish(dedup, outputStream, associations, 0);
            if result___3 != AVIF_RESULT_OK {
                return result___3;
            }
        }
    }
    let result___4: avifResult = avifEncoderWriteNclxProperty(
        dedupStream,
        outputStream,
        imageMetadata,
        associations,
        dedup,
    );
    if result___4 != AVIF_RESULT_OK {
        return result___4;
    }
    let result___5: avifResult = avifEncoderWritePaspProperty(
        dedupStream,
        outputStream,
        imageMetadata,
        associations,
        dedup,
    );
    if result___5 != AVIF_RESULT_OK {
        return result___5;
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifEncoderWriteContentLightLevelInformation(
    outputStream: *mut avifRWStream,
    clli: *const avifContentLightLevelInformationBox,
) -> avifResult {
    let result__: avifResult =
        avifRWStreamWriteBits(outputStream, (*clli).maxCLL as u32, 16) as avifResult;
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    let result___0: avifResult =
        avifRWStreamWriteBits(outputStream, (*clli).maxPALL as u32, 16) as avifResult;
    if result___0 != AVIF_RESULT_OK {
        return result___0;
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifEncoderWriteHDRProperties(
    dedupStream: *mut avifRWStream,
    outputStream: *mut avifRWStream,
    imageMetadata: *const avifImage,
    associations: *mut avifItemPropertyAssociationArray,
    dedup: *mut avifItemPropertyDedup,
) -> avifResult {
    if (*imageMetadata).clli.maxCLL as i32 != 0 || (*imageMetadata).clli.maxPALL as i32 != 0 {
        if !dedup.is_null() {
            avifItemPropertyDedupStart(dedup);
        }
        let mut clli: avifBoxMarker = 0;
        let result__: avifResult =
            avifRWStreamWriteBox(dedupStream, c"clli".as_ptr(), 0, &mut clli);
        if result__ != AVIF_RESULT_OK {
            return result__;
        }
        let result___0: avifResult =
            avifEncoderWriteContentLightLevelInformation(dedupStream, &(*imageMetadata).clli);
        if result___0 != AVIF_RESULT_OK {
            return result___0;
        }
        let result___1: avifResult = avifRWStreamFinishBox(dedupStream, clli);
        if result___1 != AVIF_RESULT_OK {
            return result___1;
        }
        if !dedup.is_null() {
            let result___2: avifResult =
                avifItemPropertyDedupFinish(dedup, outputStream, associations, 0);
            if result___2 != AVIF_RESULT_OK {
                return result___2;
            }
        }
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifEncoderWritePaspProperty(
    dedupStream: *mut avifRWStream,
    outputStream: *mut avifRWStream,
    imageMetadata: *const avifImage,
    associations: *mut avifItemPropertyAssociationArray,
    dedup: *mut avifItemPropertyDedup,
) -> avifResult {
    if (*imageMetadata).transformFlags & AVIF_TRANSFORM_PASP != 0 {
        if !dedup.is_null() {
            avifItemPropertyDedupStart(dedup);
        }
        let mut pasp: avifBoxMarker = 0;
        let result__: avifResult =
            avifRWStreamWriteBox(dedupStream, c"pasp".as_ptr(), 0, &mut pasp);
        if result__ != AVIF_RESULT_OK {
            return result__;
        }
        let result___0: avifResult =
            avifRWStreamWriteU32(dedupStream, (*imageMetadata).pasp.hSpacing);
        if result___0 != AVIF_RESULT_OK {
            return result___0;
        }
        let result___1: avifResult =
            avifRWStreamWriteU32(dedupStream, (*imageMetadata).pasp.vSpacing);
        if result___1 != AVIF_RESULT_OK {
            return result___1;
        }
        let result___2: avifResult = avifRWStreamFinishBox(dedupStream, pasp);
        if result___2 != AVIF_RESULT_OK {
            return result___2;
        }
        if !dedup.is_null() {
            let result___3: avifResult =
                avifItemPropertyDedupFinish(dedup, outputStream, associations, 0);
            if result___3 != AVIF_RESULT_OK {
                return result___3;
            }
        }
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifEncoderWriteTransformativeProperties(
    dedupStream: *mut avifRWStream,
    outputStream: *mut avifRWStream,
    imageMetadata: *const avifImage,
    associations: *mut avifItemPropertyAssociationArray,
    dedup: *mut avifItemPropertyDedup,
) -> avifResult {
    if (*imageMetadata).transformFlags & AVIF_TRANSFORM_CLAP != 0 {
        if !dedup.is_null() {
            avifItemPropertyDedupStart(dedup);
        }
        let mut clap: avifBoxMarker = 0;
        let result__: avifResult =
            avifRWStreamWriteBox(dedupStream, c"clap".as_ptr(), 0, &mut clap);
        if result__ != AVIF_RESULT_OK {
            return result__;
        }
        let result___0: avifResult =
            avifRWStreamWriteU32(dedupStream, (*imageMetadata).clap.widthN);
        if result___0 != AVIF_RESULT_OK {
            return result___0;
        }
        let result___1: avifResult =
            avifRWStreamWriteU32(dedupStream, (*imageMetadata).clap.widthD);
        if result___1 != AVIF_RESULT_OK {
            return result___1;
        }
        let result___2: avifResult =
            avifRWStreamWriteU32(dedupStream, (*imageMetadata).clap.heightN);
        if result___2 != AVIF_RESULT_OK {
            return result___2;
        }
        let result___3: avifResult =
            avifRWStreamWriteU32(dedupStream, (*imageMetadata).clap.heightD);
        if result___3 != AVIF_RESULT_OK {
            return result___3;
        }
        let result___4: avifResult =
            avifRWStreamWriteU32(dedupStream, (*imageMetadata).clap.horizOffN);
        if result___4 != AVIF_RESULT_OK {
            return result___4;
        }
        let result___5: avifResult =
            avifRWStreamWriteU32(dedupStream, (*imageMetadata).clap.horizOffD);
        if result___5 != AVIF_RESULT_OK {
            return result___5;
        }
        let result___6: avifResult =
            avifRWStreamWriteU32(dedupStream, (*imageMetadata).clap.vertOffN);
        if result___6 != AVIF_RESULT_OK {
            return result___6;
        }
        let result___7: avifResult =
            avifRWStreamWriteU32(dedupStream, (*imageMetadata).clap.vertOffD);
        if result___7 != AVIF_RESULT_OK {
            return result___7;
        }
        let result___8: avifResult = avifRWStreamFinishBox(dedupStream, clap);
        if result___8 != AVIF_RESULT_OK {
            return result___8;
        }
        if !dedup.is_null() {
            let result___9: avifResult =
                avifItemPropertyDedupFinish(dedup, outputStream, associations, 1);
            if result___9 != AVIF_RESULT_OK {
                return result___9;
            }
        }
    }
    if (*imageMetadata).transformFlags & AVIF_TRANSFORM_IROT != 0 {
        if !dedup.is_null() {
            avifItemPropertyDedupStart(dedup);
        }
        let mut irot: avifBoxMarker = 0;
        let result___10: avifResult =
            avifRWStreamWriteBox(dedupStream, c"irot".as_ptr(), 0, &mut irot);
        if result___10 != AVIF_RESULT_OK {
            return result___10;
        }
        let result___11: avifResult = avifRWStreamWriteBits(dedupStream, 0, 6);
        if result___11 != AVIF_RESULT_OK {
            return result___11;
        }
        let result___12: avifResult = avifRWStreamWriteBits(
            dedupStream,
            ((*imageMetadata).irot.angle as i32 & 0x3) as u32,
            2,
        ) as avifResult;
        if result___12 != AVIF_RESULT_OK {
            return result___12;
        }
        let result___13: avifResult = avifRWStreamFinishBox(dedupStream, irot);
        if result___13 != AVIF_RESULT_OK {
            return result___13;
        }
        if !dedup.is_null() {
            let result___14: avifResult =
                avifItemPropertyDedupFinish(dedup, outputStream, associations, 1);
            if result___14 != AVIF_RESULT_OK {
                return result___14;
            }
        }
    }
    if (*imageMetadata).transformFlags & AVIF_TRANSFORM_IMIR != 0 {
        if !dedup.is_null() {
            avifItemPropertyDedupStart(dedup);
        }
        let mut imir: avifBoxMarker = 0;
        let result___15: avifResult =
            avifRWStreamWriteBox(dedupStream, c"imir".as_ptr(), 0, &mut imir);
        if result___15 != AVIF_RESULT_OK {
            return result___15;
        }
        let result___16: avifResult = avifRWStreamWriteBits(dedupStream, 0, 7);
        if result___16 != AVIF_RESULT_OK {
            return result___16;
        }
        let result___17: avifResult = avifRWStreamWriteBits(
            dedupStream,
            (if (*imageMetadata).imir.axis as i32 != 0 {
                1
            } else {
                0
            }) as u32,
            1,
        ) as avifResult;
        if result___17 != AVIF_RESULT_OK {
            return result___17;
        }
        let result___18: avifResult = avifRWStreamFinishBox(dedupStream, imir);
        if result___18 != AVIF_RESULT_OK {
            return result___18;
        }
        if !dedup.is_null() {
            let result___19: avifResult =
                avifItemPropertyDedupFinish(dedup, outputStream, associations, 1);
            if result___19 != AVIF_RESULT_OK {
                return result___19;
            }
        }
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifRWStreamWriteHandlerBox(
    s: *mut avifRWStream,
    handlerType: *const core::ffi::c_char,
) -> avifResult {
    let mut hdlr: avifBoxMarker = 0;
    let result__: avifResult = avifRWStreamWriteFullBox(s, c"hdlr".as_ptr(), 0, 0, 0, &mut hdlr);
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    let result___0: avifResult = avifRWStreamWriteU32(s, 0);
    if result___0 != AVIF_RESULT_OK {
        return result___0;
    }
    let result___1: avifResult =
        avifRWStreamWriteChars(s, handlerType as *const core::ffi::c_char, 4);
    if result___1 != AVIF_RESULT_OK {
        return result___1;
    }
    let result___2: avifResult = avifRWStreamWriteZeros(s, 12);
    if result___2 != AVIF_RESULT_OK {
        return result___2;
    }
    let result___3: avifResult = avifRWStreamWriteChars(s, c"".as_ptr(), 1);
    if result___3 != AVIF_RESULT_OK {
        return result___3;
    }
    let result___4: avifResult = avifRWStreamFinishBox(s, hdlr);
    if result___4 != AVIF_RESULT_OK {
        return result___4;
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifEncoderWriteTrackMetaBox(
    encoder: *mut avifEncoder,
    s: *mut avifRWStream,
) -> avifResult {
    let mut metadataItemCount: u32 = 0;
    let mut largeItemIDs: avifBool = AVIF_FALSE;
    let mut itemIndex: u32 = 0;
    while itemIndex < (*(*encoder).data).items.count {
        let item: *mut avifEncoderItem = (*(*encoder).data).items.item.offset(itemIndex as isize);
        if memcmp(
            (*item).type_0.as_mut_ptr() as *const core::ffi::c_void,
            (*(*encoder).data).imageItemType as *const core::ffi::c_void,
            4,
        ) != 0
        {
            metadataItemCount = metadataItemCount.wrapping_add(1);
            largeItemIDs |= ((*item).id > u16::MAX as u32) as i32;
        }
        itemIndex = itemIndex.wrapping_add(1);
    }
    largeItemIDs |= (metadataItemCount > u16::MAX as u32) as i32;
    if metadataItemCount == 0 {
        return AVIF_RESULT_OK;
    }
    let mut meta: avifBoxMarker = 0;
    let result__: avifResult = avifRWStreamWriteFullBox(s, c"meta".as_ptr(), 0, 0, 0, &mut meta);
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    let result___0: avifResult = avifRWStreamWriteHandlerBox(s, c"pict".as_ptr());
    if result___0 != AVIF_RESULT_OK {
        return result___0;
    }
    let mut iloc: avifBoxMarker = 0;
    let result___1: avifResult = avifRWStreamWriteFullBox(
        s,
        c"iloc".as_ptr(),
        0,
        if largeItemIDs != 0 { 2 } else { 0 },
        0,
        &mut iloc,
    ) as avifResult;
    if result___1 != AVIF_RESULT_OK {
        return result___1;
    }
    let result___2: avifResult = avifRWStreamWriteBits(s, 4, 4);
    if result___2 != AVIF_RESULT_OK {
        return result___2;
    }
    let result___3: avifResult = avifRWStreamWriteBits(s, 4, 4);
    if result___3 != AVIF_RESULT_OK {
        return result___3;
    }
    let result___4: avifResult = avifRWStreamWriteBits(s, 0, 4);
    if result___4 != AVIF_RESULT_OK {
        return result___4;
    }
    let result___5: avifResult = avifRWStreamWriteBits(s, 0, 4);
    if result___5 != AVIF_RESULT_OK {
        return result___5;
    }
    if largeItemIDs != 0 {
        let result___6: avifResult = avifRWStreamWriteU32(s, metadataItemCount);
        if result___6 != AVIF_RESULT_OK {
            return result___6;
        }
    } else {
        let result___7: avifResult =
            avifRWStreamWriteU16(s, metadataItemCount as u16) as avifResult;
        if result___7 != AVIF_RESULT_OK {
            return result___7;
        }
    }
    let mut trakItemIndex: u32 = 0;
    while trakItemIndex < (*(*encoder).data).items.count {
        let item_0: *mut avifEncoderItem =
            (*(*encoder).data).items.item.offset(trakItemIndex as isize);
        if (memcmp(
            (*item_0).type_0.as_mut_ptr() as *const core::ffi::c_void,
            (*(*encoder).data).imageItemType as *const core::ffi::c_void,
            4,
        ) != 0)
        {
            if largeItemIDs != 0 {
                let result___8: avifResult = avifRWStreamWriteU32(s, (*item_0).id);
                if result___8 != AVIF_RESULT_OK {
                    return result___8;
                }
                let result___9: avifResult = avifRWStreamWriteBits(s, 0, 12);
                if result___9 != AVIF_RESULT_OK {
                    return result___9;
                }
                let result___10: avifResult = avifRWStreamWriteBits(s, 0, 4);
                if result___10 != AVIF_RESULT_OK {
                    return result___10;
                }
            } else {
                let result___11: avifResult =
                    avifRWStreamWriteU16(s, (*item_0).id as u16) as avifResult;
                if result___11 != AVIF_RESULT_OK {
                    return result___11;
                }
            }
            let result___12: avifResult = avifRWStreamWriteU16(s, 0);
            if result___12 != AVIF_RESULT_OK {
                return result___12;
            }
            let result___13: avifResult = avifRWStreamWriteU16(s, 1);
            if result___13 != AVIF_RESULT_OK {
                return result___13;
            }
            let result___14: avifResult = avifEncoderItemAddMdatFixup(item_0, s);
            if result___14 != AVIF_RESULT_OK {
                return result___14;
            }
            let result___15: avifResult = avifRWStreamWriteU32(s, 0);
            if result___15 != AVIF_RESULT_OK {
                return result___15;
            }
            let result___16: avifResult =
                avifRWStreamWriteU32(s, (*item_0).metadataPayload.size as u32) as avifResult;
            if result___16 != AVIF_RESULT_OK {
                return result___16;
            }
        }
        trakItemIndex = trakItemIndex.wrapping_add(1);
    }
    let result___17: avifResult = avifRWStreamFinishBox(s, iloc);
    if result___17 != AVIF_RESULT_OK {
        return result___17;
    }
    let mut iinf: avifBoxMarker = 0;
    let result___18: avifResult = avifRWStreamWriteFullBox(
        s,
        c"iinf".as_ptr(),
        0,
        if largeItemIDs != 0 { 1 } else { 0 },
        0,
        &mut iinf,
    ) as avifResult;
    if result___18 != AVIF_RESULT_OK {
        return result___18;
    }
    if largeItemIDs != 0 {
        let result___19: avifResult = avifRWStreamWriteU32(s, metadataItemCount);
        if result___19 != AVIF_RESULT_OK {
            return result___19;
        }
    } else {
        let result___20: avifResult =
            avifRWStreamWriteU16(s, metadataItemCount as u16) as avifResult;
        if result___20 != AVIF_RESULT_OK {
            return result___20;
        }
    }
    let mut trakItemIndex_0: u32 = 0;
    while trakItemIndex_0 < (*(*encoder).data).items.count {
        let item_1: *mut avifEncoderItem = (*(*encoder).data)
            .items
            .item
            .offset(trakItemIndex_0 as isize);
        if (memcmp(
            (*item_1).type_0.as_mut_ptr() as *const core::ffi::c_void,
            (*(*encoder).data).imageItemType as *const core::ffi::c_void,
            4,
        ) != 0)
        {
            if (*item_1).hiddenImage != 0 {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            let mut infe: avifBoxMarker = 0;
            let result___21: avifResult = avifRWStreamWriteFullBox(
                s,
                c"infe".as_ptr(),
                0,
                if largeItemIDs != 0 { 3 } else { 2 },
                0,
                &mut infe,
            ) as avifResult;
            if result___21 != AVIF_RESULT_OK {
                return result___21;
            }
            if largeItemIDs != 0 {
                let result___22: avifResult = avifRWStreamWriteU32(s, (*item_1).id);
                if result___22 != AVIF_RESULT_OK {
                    return result___22;
                }
            } else {
                let result___23: avifResult =
                    avifRWStreamWriteU16(s, (*item_1).id as u16) as avifResult;
                if result___23 != AVIF_RESULT_OK {
                    return result___23;
                }
            }
            let result___24: avifResult = avifRWStreamWriteU16(s, 0);
            if result___24 != AVIF_RESULT_OK {
                return result___24;
            }
            let result___25: avifResult = avifRWStreamWrite(
                s,
                (*item_1).type_0.as_mut_ptr() as *const core::ffi::c_void,
                4,
            );
            if result___25 != AVIF_RESULT_OK {
                return result___25;
            }
            let result___26: avifResult =
                avifRWStreamWriteChars(s, (*item_1).infeName, (*item_1).infeNameSize);
            if result___26 != AVIF_RESULT_OK {
                return result___26;
            }
            if !(*item_1).infeContentType.is_null() && (*item_1).infeContentTypeSize != 0 {
                let result___27: avifResult = avifRWStreamWriteChars(
                    s,
                    (*item_1).infeContentType,
                    (*item_1).infeContentTypeSize,
                );
                if result___27 != AVIF_RESULT_OK {
                    return result___27;
                }
            }
            let result___28: avifResult = avifRWStreamFinishBox(s, infe);
            if result___28 != AVIF_RESULT_OK {
                return result___28;
            }
        }
        trakItemIndex_0 = trakItemIndex_0.wrapping_add(1);
    }
    let result___29: avifResult = avifRWStreamFinishBox(s, iinf);
    if result___29 != AVIF_RESULT_OK {
        return result___29;
    }
    let result___30: avifResult = avifRWStreamFinishBox(s, meta);
    if result___30 != AVIF_RESULT_OK {
        return result___30;
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifWriteGridPayload(
    data: *mut avifRWData,
    gridCols: u32,
    gridRows: u32,
    gridWidth: u32,
    gridHeight: u32,
) -> avifResult {
    let gridFlags: u8 = (if gridWidth > 65535 || gridHeight > 65535 {
        1
    } else {
        0
    }) as u8;
    let mut s: avifRWStream = avifRWStream {
        raw: core::ptr::null_mut(),
        offset: 0,
        numUsedBitsInPartialByte: 0,
    };
    avifRWStreamStart(&mut s, data);
    let result__: avifResult = avifRWStreamWriteU8(&mut s, 0);
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    let result___0: avifResult = avifRWStreamWriteU8(&mut s, gridFlags);
    if result___0 != AVIF_RESULT_OK {
        return result___0;
    }
    let result___1: avifResult =
        avifRWStreamWriteU8(&mut s, gridRows.wrapping_sub(1) as u8) as avifResult;
    if result___1 != AVIF_RESULT_OK {
        return result___1;
    }
    let result___2: avifResult =
        avifRWStreamWriteU8(&mut s, gridCols.wrapping_sub(1) as u8) as avifResult;
    if result___2 != AVIF_RESULT_OK {
        return result___2;
    }
    if gridFlags as i32 & 1 != 0 {
        let result___3: avifResult = avifRWStreamWriteU32(&mut s, gridWidth);
        if result___3 != AVIF_RESULT_OK {
            return result___3;
        }
        let result___4: avifResult = avifRWStreamWriteU32(&mut s, gridHeight);
        if result___4 != AVIF_RESULT_OK {
            return result___4;
        }
    } else {
        let tmpWidth: u16 = gridWidth as u16;
        let tmpHeight: u16 = gridHeight as u16;
        let result___5: avifResult = avifRWStreamWriteU16(&mut s, tmpWidth);
        if result___5 != AVIF_RESULT_OK {
            return result___5;
        }
        let result___6: avifResult = avifRWStreamWriteU16(&mut s, tmpHeight);
        if result___6 != AVIF_RESULT_OK {
            return result___6;
        }
    }
    avifRWStreamFinishWrite(&mut s);
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifGainMapIdenticalChannels(gainMap: *const avifGainMap) -> avifBool {
    ((*gainMap).gainMapMin[0].n == (*gainMap).gainMapMin[1].n
        && (*gainMap).gainMapMin[0].n == (*gainMap).gainMapMin[2].n
        && (*gainMap).gainMapMin[0].d == (*gainMap).gainMapMin[1].d
        && (*gainMap).gainMapMin[0].d == (*gainMap).gainMapMin[2].d
        && (*gainMap).gainMapMax[0].n == (*gainMap).gainMapMax[1].n
        && (*gainMap).gainMapMax[0].n == (*gainMap).gainMapMax[2].n
        && (*gainMap).gainMapMax[0].d == (*gainMap).gainMapMax[1].d
        && (*gainMap).gainMapMax[0].d == (*gainMap).gainMapMax[2].d
        && (*gainMap).gainMapGamma[0].n == (*gainMap).gainMapGamma[1].n
        && (*gainMap).gainMapGamma[0].n == (*gainMap).gainMapGamma[2].n
        && (*gainMap).gainMapGamma[0].d == (*gainMap).gainMapGamma[1].d
        && (*gainMap).gainMapGamma[0].d == (*gainMap).gainMapGamma[2].d
        && (*gainMap).baseOffset[0].n == (*gainMap).baseOffset[1].n
        && (*gainMap).baseOffset[0].n == (*gainMap).baseOffset[2].n
        && (*gainMap).baseOffset[0].d == (*gainMap).baseOffset[1].d
        && (*gainMap).baseOffset[0].d == (*gainMap).baseOffset[2].d
        && (*gainMap).alternateOffset[0].n == (*gainMap).alternateOffset[1].n
        && (*gainMap).alternateOffset[0].n == (*gainMap).alternateOffset[2].n
        && (*gainMap).alternateOffset[0].d == (*gainMap).alternateOffset[1].d
        && (*gainMap).alternateOffset[0].d == (*gainMap).alternateOffset[2].d) as i32
}
unsafe extern "C" fn avifGainMapMetadataSize(gainMap: *const avifGainMap) -> u32 {
    let channelCount: u8 = (if avifGainMapIdenticalChannels(gainMap) != 0 {
        1
    } else {
        3
    }) as u8;
    (size_of::<u16>())
        .wrapping_mul(2)
        .wrapping_add(size_of::<u8>())
        .wrapping_add((size_of::<u32>()).wrapping_mul(4))
        .wrapping_add(
            (channelCount as usize)
                .wrapping_mul(size_of::<u32>())
                .wrapping_mul(10),
        ) as u32
}
unsafe extern "C" fn avifWriteGainmapMetadata(
    s: *mut avifRWStream,
    gainMap: *const avifGainMap,
    diag: *mut avifDiagnostics,
) -> avifResult {
    let result__: avifResult = avifGainMapValidateMetadata(gainMap, diag);
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    let offset: usize = avifRWStreamOffset(s);
    let minimumVersion: u16 = 0;
    let result___0: avifResult = avifRWStreamWriteBits(s, minimumVersion as u32, 16) as avifResult;
    if result___0 != AVIF_RESULT_OK {
        return result___0;
    }
    let writerVersion: u16 = 0;
    let result___1: avifResult = avifRWStreamWriteBits(s, writerVersion as u32, 16) as avifResult;
    if result___1 != AVIF_RESULT_OK {
        return result___1;
    }
    if minimumVersion as i32 == 0 {
        let channelCount: u8 = (if avifGainMapIdenticalChannels(gainMap) != 0 {
            1
        } else {
            3
        }) as u8;
        let result___2: avifResult =
            avifRWStreamWriteBits(s, (channelCount as i32 == 3) as i32 as u32, 1) as avifResult;
        if result___2 != AVIF_RESULT_OK {
            return result___2;
        }
        let result___3: avifResult =
            avifRWStreamWriteBits(s, (*gainMap).useBaseColorSpace as u32, 1) as avifResult;
        if result___3 != AVIF_RESULT_OK {
            return result___3;
        }
        let result___4: avifResult = avifRWStreamWriteBits(s, 0, 6);
        if result___4 != AVIF_RESULT_OK {
            return result___4;
        }
        let result___5: avifResult = avifRWStreamWriteBits(s, (*gainMap).baseHdrHeadroom.n, 32);
        if result___5 != AVIF_RESULT_OK {
            return result___5;
        }
        let result___6: avifResult = avifRWStreamWriteBits(s, (*gainMap).baseHdrHeadroom.d, 32);
        if result___6 != AVIF_RESULT_OK {
            return result___6;
        }
        let result___7: avifResult =
            avifRWStreamWriteBits(s, (*gainMap).alternateHdrHeadroom.n, 32);
        if result___7 != AVIF_RESULT_OK {
            return result___7;
        }
        let result___8: avifResult =
            avifRWStreamWriteBits(s, (*gainMap).alternateHdrHeadroom.d, 32);
        if result___8 != AVIF_RESULT_OK {
            return result___8;
        }
        let mut c: i32 = 0;
        while c < channelCount as i32 {
            let result___9: avifResult =
                avifRWStreamWriteBits(s, (*gainMap).gainMapMin[c as usize].n as u32, 32)
                    as avifResult;
            if result___9 != AVIF_RESULT_OK {
                return result___9;
            }
            let result___10: avifResult =
                avifRWStreamWriteBits(s, (*gainMap).gainMapMin[c as usize].d, 32) as avifResult;
            if result___10 != AVIF_RESULT_OK {
                return result___10;
            }
            let result___11: avifResult =
                avifRWStreamWriteBits(s, (*gainMap).gainMapMax[c as usize].n as u32, 32)
                    as avifResult;
            if result___11 != AVIF_RESULT_OK {
                return result___11;
            }
            let result___12: avifResult =
                avifRWStreamWriteBits(s, (*gainMap).gainMapMax[c as usize].d, 32) as avifResult;
            if result___12 != AVIF_RESULT_OK {
                return result___12;
            }
            let result___13: avifResult =
                avifRWStreamWriteBits(s, (*gainMap).gainMapGamma[c as usize].n, 32) as avifResult;
            if result___13 != AVIF_RESULT_OK {
                return result___13;
            }
            let result___14: avifResult =
                avifRWStreamWriteBits(s, (*gainMap).gainMapGamma[c as usize].d, 32) as avifResult;
            if result___14 != AVIF_RESULT_OK {
                return result___14;
            }
            let result___15: avifResult =
                avifRWStreamWriteBits(s, (*gainMap).baseOffset[c as usize].n as u32, 32)
                    as avifResult;
            if result___15 != AVIF_RESULT_OK {
                return result___15;
            }
            let result___16: avifResult =
                avifRWStreamWriteBits(s, (*gainMap).baseOffset[c as usize].d, 32) as avifResult;
            if result___16 != AVIF_RESULT_OK {
                return result___16;
            }
            let result___17: avifResult =
                avifRWStreamWriteBits(s, (*gainMap).alternateOffset[c as usize].n as u32, 32)
                    as avifResult;
            if result___17 != AVIF_RESULT_OK {
                return result___17;
            }
            let result___18: avifResult =
                avifRWStreamWriteBits(s, (*gainMap).alternateOffset[c as usize].d, 32)
                    as avifResult;
            if result___18 != AVIF_RESULT_OK {
                return result___18;
            }
            c += 1;
        }
    }
    if (avifRWStreamOffset(s) != offset.wrapping_add(avifGainMapMetadataSize(gainMap) as usize)) {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifWriteToneMappedImagePayload(
    data: *mut avifRWData,
    gainMap: *const avifGainMap,
    diag: *mut avifDiagnostics,
) -> avifResult {
    let mut s: avifRWStream = avifRWStream {
        raw: core::ptr::null_mut(),
        offset: 0,
        numUsedBitsInPartialByte: 0,
    };
    avifRWStreamStart(&mut s, data);
    let version: u8 = 0;
    let result__: avifResult = avifRWStreamWriteU8(&mut s, version);
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    if version as i32 == 0 {
        let result___0: avifResult = avifWriteGainmapMetadata(&mut s, gainMap, diag);
        if result___0 != AVIF_RESULT_OK {
            return result___0;
        }
    }
    avifRWStreamFinishWrite(&mut s);
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifEncoderGetGainMapSizeBytes"
)]
pub unsafe extern "C" fn avifEncoderGetGainMapSizeBytes(encoder: *mut avifEncoder) -> usize {
    (*(*encoder).data).gainMapSizeBytes
}
unsafe extern "C" fn avifImageCopyAltImageMetadata(
    altImageMetadata: *mut avifImage,
    imageWithGainMap: *const avifImage,
    gridWidth: u32,
    gridHeight: u32,
) -> avifResult {
    (*altImageMetadata).width = gridWidth;
    (*altImageMetadata).height = gridHeight;
    let result__: avifResult = avifRWDataSet(
        &mut (*altImageMetadata).icc,
        (*(*imageWithGainMap).gainMap).altICC.data,
        (*(*imageWithGainMap).gainMap).altICC.size,
    );
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    (*altImageMetadata).colorPrimaries = (*(*imageWithGainMap).gainMap).altColorPrimaries;
    (*altImageMetadata).transferCharacteristics =
        (*(*imageWithGainMap).gainMap).altTransferCharacteristics;
    (*altImageMetadata).matrixCoefficients = (*(*imageWithGainMap).gainMap).altMatrixCoefficients;
    (*altImageMetadata).yuvRange = (*(*imageWithGainMap).gainMap).altYUVRange;
    (*altImageMetadata).depth = if (*(*imageWithGainMap).gainMap).altDepth != 0 {
        (*(*imageWithGainMap).gainMap).altDepth
    } else if (*imageWithGainMap).depth > (*(*(*imageWithGainMap).gainMap).image).depth {
        (*imageWithGainMap).depth
    } else {
        (*(*(*imageWithGainMap).gainMap).image).depth
    };
    (*altImageMetadata).yuvFormat = (if (*(*imageWithGainMap).gainMap).altPlaneCount == 1 {
        AVIF_PIXEL_FORMAT_YUV400 as i32
    } else {
        AVIF_PIXEL_FORMAT_YUV444 as i32
    }) as avifPixelFormat;
    (*altImageMetadata).clli = (*(*imageWithGainMap).gainMap).altCLLI;
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifEncoderWriteSampleTransformTokens(
    s: *mut avifRWStream,
    expression: *const avifSampleTransformExpression,
) -> avifResult {
    if ((*expression).count > 255) {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    let result__: avifResult = avifRWStreamWriteU8(s, (*expression).count as u8) as avifResult;
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    let mut t: u32 = 0;
    while t < (*expression).count {
        let token: *const avifSampleTransformToken = (*expression).tokens.offset(t as isize);
        if (*token).type_0 == AVIF_SAMPLE_TRANSFORM_CONSTANT {
            let result___0: avifResult =
                avifRWStreamWriteU8(s, (*token).type_0 as u8) as avifResult;
            if result___0 != AVIF_RESULT_OK {
                return result___0;
            }
            let constant: u32 = (*token).constant as u32;
            let result___1: avifResult = avifRWStreamWriteU32(s, constant);
            if result___1 != AVIF_RESULT_OK {
                return result___1;
            }
        } else if (*token).type_0 == AVIF_SAMPLE_TRANSFORM_INPUT_IMAGE_ITEM_INDEX {
            let result___2: avifResult = avifRWStreamWriteU8(s, (*token).inputImageItemIndex);
            if result___2 != AVIF_RESULT_OK {
                return result___2;
            }
        } else {
            let result___3: avifResult =
                avifRWStreamWriteU8(s, (*token).type_0 as u8) as avifResult;
            if result___3 != AVIF_RESULT_OK {
                return result___3;
            }
        }
        t = t.wrapping_add(1);
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifEncoderWriteSampleTransformPayload(
    encoder: *mut avifEncoder,
    data: *mut avifRWData,
) -> avifResult {
    let mut s: avifRWStream = avifRWStream {
        raw: core::ptr::null_mut(),
        offset: 0,
        numUsedBitsInPartialByte: 0,
    };
    avifRWStreamStart(&mut s, data);
    let result__: avifResult = avifRWStreamWriteBits(&mut s, 0, 2);
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    let result___0: avifResult = avifRWStreamWriteBits(&mut s, 0, 4);
    if result___0 != AVIF_RESULT_OK {
        return result___0;
    }
    let result___1: avifResult =
        avifRWStreamWriteBits(&mut s, AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_32, 2);
    if result___1 != AVIF_RESULT_OK {
        return result___1;
    }
    let mut expression: avifSampleTransformExpression = avifSampleTransformExpression {
        tokens: core::ptr::null_mut(),
        elementSize: 0,
        count: 0,
        capacity: 0,
    };
    let result___2: avifResult =
        avifSampleTransformRecipeToExpression((*encoder).sampleTransformRecipe, &mut expression);
    if result___2 != AVIF_RESULT_OK {
        return result___2;
    }
    let result: avifResult = avifEncoderWriteSampleTransformTokens(&mut s, &expression);
    avifArrayDestroy(
        &mut expression as *mut avifSampleTransformExpression as *mut core::ffi::c_void,
    );
    if result != AVIF_RESULT_OK {
        avifDiagnosticsPrintf(
            &mut (*encoder).diag as *mut avifDiagnostics,
            c"Failed to write sample transform metadata for recipe %d".as_ptr(),
            (*encoder).sampleTransformRecipe as i32,
        );
        return result;
    }
    avifRWStreamFinishWrite(&mut s);
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifEncoderDataCreateExifItem(
    data: *mut avifEncoderData,
    exif: *const avifRWData,
) -> avifResult {
    let mut exifTiffHeaderOffset: usize = 0;
    let result: avifResult =
        avifGetExifTiffHeaderOffset((*exif).data, (*exif).size, &mut exifTiffHeaderOffset);
    if result != AVIF_RESULT_OK {
        return result;
    }
    let mut exifItem: *mut avifEncoderItem = core::ptr::null_mut();
    let result__: avifResult = avifEncoderDataCreateItem(
        data,
        c"Exif".as_ptr(),
        c"Exif".as_ptr(),
        5,
        0,
        &mut exifItem,
    );
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    (*exifItem).irefToID = (*data).primaryItemID;
    (*exifItem).irefType = c"cdsc".as_ptr();
    let offset32bit: u32 = avifHTONL(exifTiffHeaderOffset as u32);
    let result___0: avifResult = avifRWDataRealloc(
        &mut (*exifItem).metadataPayload,
        (size_of::<u32>()).wrapping_add((*exif).size),
    );
    if result___0 != AVIF_RESULT_OK {
        return result___0;
    }
    memcpy(
        (*exifItem).metadataPayload.data as *mut core::ffi::c_void,
        &offset32bit as *const u32 as *const core::ffi::c_void,
        size_of::<u32>(),
    );
    memcpy(
        (*exifItem).metadataPayload.data.add(size_of::<u32>()) as *mut core::ffi::c_void,
        (*exif).data as *const core::ffi::c_void,
        (*exif).size,
    );
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifEncoderDataCreateXMPItem(
    data: *mut avifEncoderData,
    xmp: *const avifRWData,
) -> avifResult {
    let mut xmpItem: *mut avifEncoderItem = core::ptr::null_mut();
    let result__: avifResult =
        avifEncoderDataCreateItem(data, c"mime".as_ptr(), c"XMP".as_ptr(), 4, 0, &mut xmpItem);
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    (*xmpItem).irefToID = (*data).primaryItemID;
    (*xmpItem).irefType = c"cdsc".as_ptr();
    (*xmpItem).infeContentType = core::ptr::addr_of!(xmpContentType).cast::<core::ffi::c_char>();
    (*xmpItem).infeContentTypeSize = xmpContentTypeSize;
    let result___0: avifResult =
        avifRWDataSet(&mut (*xmpItem).metadataPayload, (*xmp).data, (*xmp).size);
    if result___0 != AVIF_RESULT_OK {
        return result___0;
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifImageCopyAndPad(
    dstImage: *mut avifImage,
    srcImage: *const avifImage,
    dstWidth: u32,
    dstHeight: u32,
) -> avifResult {
    if dstImage.is_null() {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    if !((*dstImage).width == 0 && (*dstImage).height == 0) {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    if (dstWidth < (*srcImage).width) {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    if (dstHeight < (*srcImage).height) {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    let result__: avifResult = avifImageCopy(dstImage, srcImage, 0);
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    (*dstImage).width = dstWidth;
    (*dstImage).height = dstHeight;
    if !((*srcImage).yuvPlanes[AVIF_CHAN_Y as i32 as usize]).is_null() {
        let result___0: avifResult = avifImageAllocatePlanes(dstImage, AVIF_PLANES_YUV);
        if result___0 != AVIF_RESULT_OK {
            return result___0;
        }
    }
    if !(*srcImage).alphaPlane.is_null() {
        let result___1: avifResult = avifImageAllocatePlanes(dstImage, AVIF_PLANES_A);
        if result___1 != AVIF_RESULT_OK {
            return result___1;
        }
    }
    let usesU16: avifBool = avifImageUsesU16(srcImage);
    let mut plane: i32 = AVIF_CHAN_Y as i32;
    while plane <= AVIF_CHAN_A as i32 {
        let mut srcRow: *const u8 = avifImagePlane(srcImage, plane);
        let srcRowBytes: u32 = avifImagePlaneRowBytes(srcImage, plane);
        let srcPlaneWidth: u32 = avifImagePlaneWidth(srcImage, plane);
        let srcPlaneHeight: u32 = avifImagePlaneHeight(srcImage, plane);
        let srcPlaneWidthBytes: usize = (srcPlaneWidth as usize) << usesU16;
        let mut dstRow: *mut u8 = avifImagePlane(dstImage, plane);
        let dstRowBytes: u32 = avifImagePlaneRowBytes(dstImage, plane);
        let dstPlaneWidth: u32 = avifImagePlaneWidth(dstImage, plane);
        let dstPlaneHeight: u32 = avifImagePlaneHeight(dstImage, plane);
        let dstPlaneWidthBytes: usize = (dstPlaneWidth as usize) << usesU16;
        let mut j: u32 = 0;
        while j < srcPlaneHeight {
            memcpy(
                dstRow as *mut core::ffi::c_void,
                srcRow as *const core::ffi::c_void,
                srcPlaneWidthBytes,
            );
            if dstPlaneWidth > srcPlaneWidth {
                if usesU16 != 0 {
                    let dstRow16: *mut u16 = dstRow as *mut u16;
                    let mut x: u32 = srcPlaneWidth;
                    while x < dstPlaneWidth {
                        *dstRow16.offset(x as isize) =
                            *dstRow16.offset(srcPlaneWidth.wrapping_sub(1) as isize);
                        x = x.wrapping_add(1);
                    }
                } else {
                    memset(
                        dstRow.offset(srcPlaneWidth as isize) as *mut core::ffi::c_void,
                        *dstRow.offset(srcPlaneWidth.wrapping_sub(1) as isize) as i32,
                        dstPlaneWidth.wrapping_sub(srcPlaneWidth) as usize,
                    );
                }
            }
            srcRow = srcRow.offset(srcRowBytes as isize);
            dstRow = dstRow.offset(dstRowBytes as isize);
            j = j.wrapping_add(1);
        }
        let mut j_0: u32 = srcPlaneHeight;
        while j_0 < dstPlaneHeight {
            memcpy(
                dstRow as *mut core::ffi::c_void,
                dstRow.offset(-(dstRowBytes as isize)) as *const core::ffi::c_void,
                dstPlaneWidthBytes,
            );
            dstRow = dstRow.offset(dstRowBytes as isize);
            j_0 = j_0.wrapping_add(1);
        }
        plane += 1;
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifGetQuality(mut quality: i32, minQuantizer: i32, maxQuantizer: i32) -> i32 {
    let mut quantizer: i32 = 0;
    if quality == AVIF_QUALITY_DEFAULT {
        quantizer = (minQuantizer + maxQuantizer) / 2;
        quantizer = if quantizer < 0 {
            0
        } else if (63) < quantizer {
            63
        } else {
            quantizer
        };
        quality = ((63 - quantizer) * 100 + 31) / 63;
    } else {
        quality = if quality < 0 {
            0
        } else if (100) < quality {
            100
        } else {
            quality
        };
    }
    quality
}
static mut infeNameColor: [core::ffi::c_char; 6] =
    unsafe { ::core::mem::transmute::<[u8; 6], [core::ffi::c_char; 6]>(*b"Color\0") };
static mut infeNameAlpha: [core::ffi::c_char; 6] =
    unsafe { ::core::mem::transmute::<[u8; 6], [core::ffi::c_char; 6]>(*b"Alpha\0") };
static mut infeNameGainMap: [core::ffi::c_char; 5] =
    unsafe { ::core::mem::transmute::<[u8; 5], [core::ffi::c_char; 5]>(*b"GMap\0") };
static mut infeNameSampleTransform: [core::ffi::c_char; 16] =
    unsafe { ::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"SampleTransform\0") };
unsafe extern "C" fn getInfeName(itemCategory: avifItemCategory) -> *const core::ffi::c_char {
    if avifIsAlpha(itemCategory) != 0 {
        return core::ptr::addr_of!(infeNameAlpha).cast::<core::ffi::c_char>();
    }
    if itemCategory == AVIF_ITEM_GAIN_MAP {
        return core::ptr::addr_of!(infeNameGainMap).cast::<core::ffi::c_char>();
    }
    if itemCategory >= AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR
        && itemCategory
            <= (AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
                + (AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
                    - AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR as i32)
                - 1) as u32
    {
        return core::ptr::addr_of!(infeNameSampleTransform).cast::<core::ffi::c_char>();
    }
    core::ptr::addr_of!(infeNameColor).cast::<core::ffi::c_char>()
}
unsafe extern "C" fn avifEncoderAddImageItems(
    encoder: *mut avifEncoder,
    gridCols: u32,
    gridRows: u32,
    gridWidth: u32,
    gridHeight: u32,
    itemCategory: avifItemCategory,
    topLevelItemID: *mut u32,
) -> avifResult {
    let cellCount: u32 = gridCols.wrapping_mul(gridRows);
    let infeName: *const core::ffi::c_char = getInfeName(itemCategory);
    let infeNameSize: usize = strlen(infeName).wrapping_add(1);
    if cellCount > 1 {
        let mut gridItem: *mut avifEncoderItem = core::ptr::null_mut();
        let result__: avifResult = avifEncoderDataCreateItem(
            (*encoder).data as *mut avifEncoderData,
            c"grid".as_ptr(),
            infeName,
            infeNameSize,
            0,
            &mut gridItem,
        );
        if result__ != AVIF_RESULT_OK {
            return result__;
        }
        let result___0: avifResult = avifWriteGridPayload(
            &mut (*gridItem).metadataPayload,
            gridCols,
            gridRows,
            gridWidth,
            gridHeight,
        );
        if result___0 != AVIF_RESULT_OK {
            return result___0;
        }
        (*gridItem).itemCategory = itemCategory;
        (*gridItem).gridCols = gridCols;
        (*gridItem).gridRows = gridRows;
        (*gridItem).gridWidth = gridWidth;
        (*gridItem).gridHeight = gridHeight;
        *topLevelItemID = (*gridItem).id;
    }
    let mut cellIndex: u32 = 0;
    while cellIndex < cellCount {
        let mut item: *mut avifEncoderItem = core::ptr::null_mut();
        let result___1: avifResult = avifEncoderDataCreateItem(
            (*encoder).data as *mut avifEncoderData,
            (*(*encoder).data).imageItemType,
            infeName,
            infeNameSize,
            cellIndex,
            &mut item,
        );
        if result___1 != AVIF_RESULT_OK {
            return result___1;
        }
        let result___2: avifResult = avifCodecCreate(
            (*encoder).codecChoice,
            AVIF_CODEC_FLAG_CAN_ENCODE,
            &mut (*item).codec,
        );
        if result___2 != AVIF_RESULT_OK {
            return result___2;
        }
        (*(*item).codec).csOptions = (*encoder).csOptions;
        (*(*item).codec).diag = &mut (*encoder).diag;
        (*item).itemCategory = itemCategory;
        (*item).extraLayerCount = (*encoder).extraLayerCount;
        if cellCount > 1 {
            (*item).dimgFromID = *topLevelItemID;
            (*item).hiddenImage = AVIF_TRUE;
        } else {
            *topLevelItemID = (*item).id;
        }
        cellIndex = cellIndex.wrapping_add(1);
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifEncoderCreateBitDepthExtensionItems(
    encoder: *mut avifEncoder,
    gridCols: u32,
    gridRows: u32,
    gridWidth: u32,
    gridHeight: u32,
    colorItemID: u32,
) -> avifResult {
    if !((*encoder).sampleTransformRecipe == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_8B_8B
        || (*encoder).sampleTransformRecipe == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_4B
        || (*encoder).sampleTransformRecipe
            == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_8B_OVERLAP_4B)
    {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    let mut sampleTransformItem: *mut avifEncoderItem = core::ptr::null_mut();
    let result__: avifResult = avifEncoderDataCreateItem(
        (*encoder).data as *mut avifEncoderData,
        c"sato".as_ptr(),
        core::ptr::addr_of!(infeNameSampleTransform).cast::<core::ffi::c_char>(),
        strlen(core::ptr::addr_of!(infeNameSampleTransform).cast::<core::ffi::c_char>())
            .wrapping_add(1),
        0,
        &mut sampleTransformItem,
    );
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    let result___0: avifResult = avifEncoderWriteSampleTransformPayload(
        encoder,
        &mut (*sampleTransformItem).metadataPayload,
    );
    if result___0 != AVIF_RESULT_OK {
        return result___0;
    }
    (*sampleTransformItem).itemCategory = AVIF_ITEM_SAMPLE_TRANSFORM;
    let sampleTransformItemID: u32 = (*sampleTransformItem).id;
    if ((*(*encoder).data).alternativeItemIDs.count != 0) {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    let mut alternativeItemID: *mut u32 = avifArrayPush(
        &mut (*(*encoder).data).alternativeItemIDs as *mut avifEncoderItemIdArray
            as *mut core::ffi::c_void,
    ) as *mut u32;
    if alternativeItemID.is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    *alternativeItemID = (*sampleTransformItem).id;
    alternativeItemID = avifArrayPush(
        &mut (*(*encoder).data).alternativeItemIDs as *mut avifEncoderItemIdArray
            as *mut core::ffi::c_void,
    ) as *mut u32;
    if alternativeItemID.is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    *alternativeItemID = colorItemID;
    let mut bitDepthExtensionColorItemId: u32 = 0;
    let result___1: avifResult = avifEncoderAddImageItems(
        encoder,
        gridCols,
        gridRows,
        gridWidth,
        gridHeight,
        AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR,
        &mut bitDepthExtensionColorItemId,
    );
    if result___1 != AVIF_RESULT_OK {
        return result___1;
    }
    let mut bitDepthExtensionColorItem: *mut avifEncoderItem = avifEncoderDataFindItemByID(
        (*encoder).data as *mut avifEncoderData,
        bitDepthExtensionColorItemId,
    );
    (*bitDepthExtensionColorItem).hiddenImage = AVIF_TRUE;
    if (colorItemID >= bitDepthExtensionColorItemId) {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    let colorItem: *mut avifEncoderItem =
        avifEncoderDataFindItemByID((*encoder).data as *mut avifEncoderData, colorItemID);
    if colorItem.is_null() {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    if ((*colorItem).dimgFromID != 0) {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    (*colorItem).dimgFromID = sampleTransformItemID;
    (*bitDepthExtensionColorItem).dimgFromID = sampleTransformItemID;
    if (*(*encoder).data).alphaPresent != 0 {
        let mut bitDepthExtensionAlphaItemId: u32 = 0;
        let result___2: avifResult = avifEncoderAddImageItems(
            encoder,
            gridCols,
            gridRows,
            gridWidth,
            gridHeight,
            AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA,
            &mut bitDepthExtensionAlphaItemId,
        );
        if result___2 != AVIF_RESULT_OK {
            return result___2;
        }
        let bitDepthExtensionAlphaItem: *mut avifEncoderItem = avifEncoderDataFindItemByID(
            (*encoder).data as *mut avifEncoderData,
            bitDepthExtensionAlphaItemId,
        );
        (*bitDepthExtensionAlphaItem).irefType = c"auxl".as_ptr();
        (*bitDepthExtensionAlphaItem).irefToID = bitDepthExtensionColorItemId;
        if (*(*(*encoder).data).imageMetadata).alphaPremultiplied != 0 {
            bitDepthExtensionColorItem = avifEncoderDataFindItemByID(
                (*encoder).data as *mut avifEncoderData,
                bitDepthExtensionColorItemId,
            );
            (*bitDepthExtensionColorItem).irefType = c"prem".as_ptr();
            (*bitDepthExtensionColorItem).irefToID = bitDepthExtensionAlphaItemId;
        }
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifImageApplyImgOpConst(
    result: *mut avifImage,
    mut inputImageItem: *const avifImage,
    op: avifSampleTransformTokenType,
    constant: i32,
    planes: avifPlanesFlags,
) -> avifResult {
    let tokens: [avifSampleTransformToken; 3] = [
        avifSampleTransformToken {
            type_0: AVIF_SAMPLE_TRANSFORM_INPUT_IMAGE_ITEM_INDEX,
            constant: 0,
            inputImageItemIndex: 1,
        },
        avifSampleTransformToken {
            type_0: AVIF_SAMPLE_TRANSFORM_CONSTANT,
            constant,
            inputImageItemIndex: 0,
        },
        avifSampleTransformToken {
            type_0: op as u8 as avifSampleTransformTokenType,
            constant: 0,
            inputImageItemIndex: 0,
        },
    ];
    avifImageApplyOperations(
        result,
        AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_32,
        3,
        tokens.as_ptr(),
        1,
        &mut inputImageItem,
        planes,
    )
}
unsafe extern "C" fn avifImageCreateAllocate(
    sampleTransformedImage: *mut *mut avifImage,
    reference: *const avifImage,
    numBits: u32,
    planes: avifPlanesFlag,
) -> avifResult {
    *sampleTransformedImage = avifImageCreate(
        (*reference).width,
        (*reference).height,
        numBits,
        (*reference).yuvFormat,
    );
    if (*sampleTransformedImage).is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    avifImageAllocatePlanes(*sampleTransformedImage, planes)
}
unsafe extern "C" fn avifEncoderDecodeSatoBaseImage(
    encoder: *mut avifEncoder,
    cellIndex: u32,
    original: *const avifImage,
    numBits: u32,
    planes: avifPlanesFlag,
    codec: *mut *mut avifCodec,
    decodedBaseImage: *mut *mut avifImage,
) -> avifResult {
    let mut sample: avifDecodeSample = avifDecodeSample {
        data: avifROData {
            data: core::ptr::null(),
            size: 0,
        },
        ownsData: 0,
        partialData: 0,
        itemID: 0,
        offset: 0,
        size: 0,
        spatialID: 0,
        sync: 0,
    };
    memset(
        &mut sample as *mut avifDecodeSample as *mut core::ffi::c_void,
        0,
        size_of::<avifDecodeSample>(),
    );
    sample.spatialID = AVIF_SPATIAL_ID_UNSET as u8;
    let mut itemIndex: u32 = 0;
    while itemIndex < (*(*encoder).data).items.count {
        let item: *mut avifEncoderItem = (*(*encoder).data).items.item.offset(itemIndex as isize);
        if !(*item).codec.is_null() {
            if !(((*item).itemCategory != AVIF_ITEM_COLOR || planes != AVIF_PLANES_YUV)
                && ((*item).itemCategory != AVIF_ITEM_ALPHA || planes != AVIF_PLANES_A))
            {
                if ((*item).cellIndex == cellIndex) {
                    if (*item).encodeOutput.is_null() {
                        return AVIF_RESULT_INTERNAL_ERROR;
                    }
                    if ((*(*item).encodeOutput).samples.count != 1) {
                        return AVIF_RESULT_INTERNAL_ERROR;
                    }
                    if ((*((*(*item).encodeOutput).samples.sample)).data.size == 0) {
                        return AVIF_RESULT_INTERNAL_ERROR;
                    }
                    if (sample.data.size != 0) {
                        return AVIF_RESULT_INTERNAL_ERROR;
                    }
                    sample.data.data = (*((*(*item).encodeOutput).samples.sample)).data.data;
                    sample.data.size = (*((*(*item).encodeOutput).samples.sample)).data.size;
                }
            }
        }
        itemIndex = itemIndex.wrapping_add(1);
    }
    if (sample.data.size == 0) {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    let result__: avifResult =
        avifCodecCreate(AVIF_CODEC_CHOICE_AUTO, AVIF_CODEC_FLAG_CAN_DECODE, codec);
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    (**codec).diag = &mut (*encoder).diag;
    (**codec).maxThreads = (*encoder).maxThreads;
    (**codec).imageSizeLimit = AVIF_DEFAULT_IMAGE_SIZE_LIMIT as u32;
    (**codec).imageDimensionLimit = AVIF_DEFAULT_IMAGE_DIMENSION_LIMIT as u32;
    let result___0: avifResult =
        avifImageCreateAllocate(decodedBaseImage, original, numBits, planes);
    if result___0 != AVIF_RESULT_OK {
        return result___0;
    }
    let mut isLimitedRangeAlpha: avifBool = AVIF_FALSE;
    if (**codec).getNextImage.expect("non-null function pointer")(
        *codec,
        &mut sample,
        (planes == AVIF_PLANES_A) as i32,
        &mut isLimitedRangeAlpha,
        *decodedBaseImage,
    ) == 0
    {
        return AVIF_RESULT_ENCODE_SAMPLE_TRANSFORM_FAILED;
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifEncoderCreateSatoImage(
    encoder: *mut avifEncoder,
    item: *const avifEncoderItem,
    itemWillBeEncodedLosslessly: avifBool,
    image: *const avifImage,
    sampleTransformedImage: *mut *mut avifImage,
) -> avifResult {
    let planes: avifPlanesFlag = (if avifIsAlpha((*item).itemCategory) != 0 {
        AVIF_PLANES_A as i32
    } else {
        AVIF_PLANES_YUV as i32
    }) as avifPlanesFlag;
    let isBase: avifBool =
        ((*item).itemCategory == AVIF_ITEM_COLOR || (*item).itemCategory == AVIF_ITEM_ALPHA) as i32;
    if isBase == 0 {
        if !((*item).itemCategory >= AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR
            && (*item).itemCategory
                <= (AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
                    + (AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
                        - AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR as i32)
                    - 1) as u32)
        {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
    }
    if (*encoder).sampleTransformRecipe == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_8B_8B {
        if isBase != 0 {
            let result__: avifResult =
                avifImageCreateAllocate(sampleTransformedImage, image, 8, planes);
            if result__ != AVIF_RESULT_OK {
                return result__;
            }
            let result___0: avifResult = avifImageApplyImgOpConst(
                *sampleTransformedImage,
                image,
                AVIF_SAMPLE_TRANSFORM_QUOTIENT,
                256,
                planes,
            );
            if result___0 != AVIF_RESULT_OK {
                return result___0;
            }
        } else {
            let result___1: avifResult =
                avifImageCreateAllocate(sampleTransformedImage, image, 8, planes);
            if result___1 != AVIF_RESULT_OK {
                return result___1;
            }
            let result___2: avifResult = avifImageApplyImgOpConst(
                *sampleTransformedImage,
                image,
                AVIF_SAMPLE_TRANSFORM_AND,
                255,
                planes,
            );
            if result___2 != AVIF_RESULT_OK {
                return result___2;
            }
        }
    } else if (*encoder).sampleTransformRecipe == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_4B {
        if isBase != 0 {
            let result___3: avifResult =
                avifImageCreateAllocate(sampleTransformedImage, image, 12, planes);
            if result___3 != AVIF_RESULT_OK {
                return result___3;
            }
            let result___4: avifResult = avifImageApplyImgOpConst(
                *sampleTransformedImage,
                image,
                AVIF_SAMPLE_TRANSFORM_QUOTIENT,
                16,
                planes,
            );
            if result___4 != AVIF_RESULT_OK {
                return result___4;
            }
        } else {
            let result___5: avifResult =
                avifImageCreateAllocate(sampleTransformedImage, image, 8, planes);
            if result___5 != AVIF_RESULT_OK {
                return result___5;
            }
            let result___6: avifResult = avifImageApplyImgOpConst(
                *sampleTransformedImage,
                image,
                AVIF_SAMPLE_TRANSFORM_AND,
                15,
                planes,
            );
            if result___6 != AVIF_RESULT_OK {
                return result___6;
            }
            let result___7: avifResult = avifImageApplyImgOpConst(
                *sampleTransformedImage,
                *sampleTransformedImage,
                AVIF_SAMPLE_TRANSFORM_PRODUCT,
                16,
                planes,
            );
            if result___7 != AVIF_RESULT_OK {
                return result___7;
            }
            if itemWillBeEncodedLosslessly == 0 {
                let result___8: avifResult = avifImageApplyImgOpConst(
                    *sampleTransformedImage,
                    *sampleTransformedImage,
                    AVIF_SAMPLE_TRANSFORM_SUM,
                    7,
                    planes,
                );
                if result___8 != AVIF_RESULT_OK {
                    return result___8;
                }
            }
        }
    } else {
        if ((*encoder).sampleTransformRecipe
            != AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_8B_OVERLAP_4B)
        {
            return AVIF_RESULT_NOT_IMPLEMENTED;
        }
        if isBase != 0 {
            let result___9: avifResult =
                avifImageCreateAllocate(sampleTransformedImage, image, 12, planes);
            if result___9 != AVIF_RESULT_OK {
                return result___9;
            }
            let result___10: avifResult = avifImageApplyImgOpConst(
                *sampleTransformedImage,
                image,
                AVIF_SAMPLE_TRANSFORM_QUOTIENT,
                16,
                planes,
            );
            if result___10 != AVIF_RESULT_OK {
                return result___10;
            }
        } else {
            let result___11: avifResult =
                avifImageCreateAllocate(sampleTransformedImage, image, 8, planes);
            if result___11 != AVIF_RESULT_OK {
                return result___11;
            }
            let mut codec: *mut avifCodec = core::ptr::null_mut();
            let mut decodedBaseImage: *mut avifImage = core::ptr::null_mut();
            let mut result: avifResult = avifEncoderDecodeSatoBaseImage(
                encoder,
                (*item).cellIndex,
                image,
                12,
                planes,
                &mut codec,
                &mut decodedBaseImage,
            );
            if result == AVIF_RESULT_OK {
                let tokens: [avifSampleTransformToken; 7] = [
                    avifSampleTransformToken {
                        type_0: AVIF_SAMPLE_TRANSFORM_INPUT_IMAGE_ITEM_INDEX,
                        constant: 0,
                        inputImageItemIndex: 1,
                    },
                    avifSampleTransformToken {
                        type_0: AVIF_SAMPLE_TRANSFORM_INPUT_IMAGE_ITEM_INDEX,
                        constant: 0,
                        inputImageItemIndex: 2,
                    },
                    avifSampleTransformToken {
                        type_0: AVIF_SAMPLE_TRANSFORM_CONSTANT,
                        constant: 16,
                        inputImageItemIndex: 0,
                    },
                    avifSampleTransformToken {
                        type_0: AVIF_SAMPLE_TRANSFORM_PRODUCT,
                        constant: 0,
                        inputImageItemIndex: 0,
                    },
                    avifSampleTransformToken {
                        type_0: AVIF_SAMPLE_TRANSFORM_DIFFERENCE,
                        constant: 0,
                        inputImageItemIndex: 0,
                    },
                    avifSampleTransformToken {
                        type_0: AVIF_SAMPLE_TRANSFORM_CONSTANT,
                        constant: 128,
                        inputImageItemIndex: 0,
                    },
                    avifSampleTransformToken {
                        type_0: AVIF_SAMPLE_TRANSFORM_SUM,
                        constant: 0,
                        inputImageItemIndex: 0,
                    },
                ];
                let mut inputImageItems: [*const avifImage; 2] =
                    [image, decodedBaseImage as *const avifImage];
                result = avifImageApplyOperations(
                    *sampleTransformedImage,
                    AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_32,
                    7,
                    tokens.as_ptr(),
                    2,
                    inputImageItems.as_mut_ptr(),
                    planes,
                );
            }
            if !decodedBaseImage.is_null() {
                avifImageDestroy(decodedBaseImage);
            }
            if !codec.is_null() {
                avifCodecDestroy(codec);
            }
            let result___12: avifResult = result;
            if result___12 != AVIF_RESULT_OK {
                return result___12;
            }
        }
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifEncoderCreateBitDepthExtensionImage(
    encoder: *mut avifEncoder,
    item: *const avifEncoderItem,
    itemWillBeEncodedLosslessly: avifBool,
    image: *const avifImage,
    sampleTransformedImage: *mut *mut avifImage,
) -> avifResult {
    if ((*image).depth != 16) {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    *sampleTransformedImage = core::ptr::null_mut();
    let result: avifResult = avifEncoderCreateSatoImage(
        encoder,
        item,
        itemWillBeEncodedLosslessly,
        image,
        sampleTransformedImage,
    );
    if result != AVIF_RESULT_OK && !(*sampleTransformedImage).is_null() {
        avifImageDestroy(*sampleTransformedImage);
    }
    result
}
unsafe extern "C" fn avifEncoderGetCodecType(encoder: *const avifEncoder) -> avifCodecType {
    avifCodecTypeFromChoice((*encoder).codecChoice, AVIF_CODEC_FLAG_CAN_ENCODE)
}
unsafe extern "C" fn avifEncoderValidateSize(
    encoder: *mut avifEncoder,
    gridCols: u32,
    gridRows: u32,
    firstCell: *const avifImage,
) -> avifResult {
    if avifEncoderSizeIsSet(encoder) == 0 {
        if (*(*encoder).data).items.count == 0 {
            return AVIF_RESULT_OK;
        }
        if (*firstCell).width != (*(*(*encoder).data).imageMetadata).width
            || (*firstCell).height != (*(*(*encoder).data).imageMetadata).height
        {
            avifDiagnosticsPrintf(
                &mut (*encoder).diag as *mut avifDiagnostics,
                c"All images must have the same width/height unless avifEncoder.width/height is set".as_ptr(),
            );
            return AVIF_RESULT_INVALID_ARGUMENT;
        }
        if (*(*encoder).data).frames.count == (*encoder).extraLayerCount
            && avifScalingModeIsNoScaling(&(*encoder).scalingMode) == 0
        {
            avifDiagnosticsPrintf(
                &mut (*encoder).diag as *mut avifDiagnostics,
                c"The last layer must not be scaled, but got scalingMode=(%d/%d, %d/%d)".as_ptr(),
                (*encoder).scalingMode.horizontal.n,
                (*encoder).scalingMode.horizontal.d,
                (*encoder).scalingMode.vertical.n,
                (*encoder).scalingMode.vertical.d,
            );
            return AVIF_RESULT_INVALID_ARGUMENT;
        }
        return AVIF_RESULT_OK;
    }
    if (*encoder).width == 0 || (*encoder).height == 0 {
        avifDiagnosticsPrintf(
            &mut (*encoder).diag as *mut avifDiagnostics,
            c"avifEncoder.width and avifEncoder.height must either both be zero or both be nonzero"
                .as_ptr(),
        );
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    if gridCols > 1 || gridRows > 1 {
        avifDiagnosticsPrintf(
            &mut (*encoder).diag as *mut avifDiagnostics,
            c"avifEncoder.width/height cannot be set with grid images".as_ptr(),
        );
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    if avifScalingModeIsNoScaling(&(*encoder).scalingMode) == 0 {
        avifDiagnosticsPrintf(
            &mut (*encoder).diag as *mut avifDiagnostics,
            c"avifEncoder.width/height cannot be set together with encoder->scalingMode".as_ptr(),
        );
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    if (*encoder).sampleTransformRecipe != AVIF_SAMPLE_TRANSFORM_NONE {
        avifDiagnosticsPrintf(
            &mut (*encoder).diag as *mut avifDiagnostics,
            c"avifEncoder.width/height cannot be set with sample transforms".as_ptr(),
        );
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    if !(*firstCell).gainMap.is_null() && !((*(*firstCell).gainMap).image).is_null() {
        avifDiagnosticsPrintf(
            &mut (*encoder).diag as *mut avifDiagnostics,
            c"avifEncoder.width/height cannot be set with gain maps".as_ptr(),
        );
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    if (*encoder).extraLayerCount == 0 {
        avifDiagnosticsPrintf(
            &mut (*encoder).diag as *mut avifDiagnostics,
            c"avifEncoder.width/height can only be set for layered images (extraLayerCount > 0)"
                .as_ptr(),
        );
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    if (*encoder).width < (*firstCell).width || (*encoder).height < (*firstCell).height {
        avifDiagnosticsPrintf(
            &mut (*encoder).diag as *mut avifDiagnostics,
            c"avifEncoder.width/height %ux%u must be at least the coded image size %ux%u".as_ptr(),
            (*encoder).width,
            (*encoder).height,
            (*firstCell).width,
            (*firstCell).height,
        );
        return AVIF_RESULT_INCOMPATIBLE_IMAGE;
    }
    if (*(*encoder).data).frames.count == (*encoder).extraLayerCount
        && ((*encoder).width != (*firstCell).width || (*encoder).height != (*firstCell).height)
    {
        avifDiagnosticsPrintf(
            &mut (*encoder).diag as *mut avifDiagnostics,
            c"avifEncoder.width/height %ux%u must exactly match the coded size %ux%u of the last layer".as_ptr(),
            (*encoder).width,
            (*encoder).height,
            (*firstCell).width,
            (*firstCell).height,
        );
        return AVIF_RESULT_INCOMPATIBLE_IMAGE;
    }
    if (*firstCell).transformFlags & AVIF_TRANSFORM_CLAP != 0 {
        let mut cropRect: avifCropRect = avifCropRect {
            x: 0,
            y: 0,
            width: 0,
            height: 0,
        };
        if avifCropRectFromCleanApertureBox(
            &mut cropRect,
            &(*firstCell).clap,
            (*encoder).width,
            (*encoder).height,
            &mut (*encoder).diag,
        ) == 0
        {
            return AVIF_RESULT_INVALID_ARGUMENT;
        }
    }
    if (*(*encoder).data).items.count > 0
        && (*encoder).extraLayerCount > 0
        && avifImageHasEquivalentTransformProperties(firstCell, (*(*encoder).data).imageMetadata)
            == 0
    {
        avifDiagnosticsPrintf(
            &mut (*encoder).diag as *mut avifDiagnostics,
            c"When avifEncoder.width/height is set, 'pasp', 'clap', 'irot' and 'imir' must match across layers".as_ptr(),
        );
        return AVIF_RESULT_INCOMPATIBLE_IMAGE;
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifEncoderDataShouldForceKeyframeForAlpha(
    data: *const avifEncoderData,
    colorItem: *const avifEncoderItem,
    addImageFlags: avifAddImageFlags,
) -> avifBool {
    if (*data).alphaPresent == 0 {
        return AVIF_FALSE;
    }
    if addImageFlags & AVIF_ADD_IMAGE_FLAG_SINGLE != 0 {
        return AVIF_FALSE;
    }
    if (*data).frames.count == 0 {
        return AVIF_FALSE;
    }
    let colorFramesOutputSoFar: u32 = (*(*colorItem).encodeOutput).samples.count;
    let isLaggedOutput: avifBool =
        ((*data).frames.count.wrapping_add(1) != colorFramesOutputSoFar) as i32;
    if isLaggedOutput != 0 {
        return AVIF_FALSE;
    }
    (*(*(*colorItem).encodeOutput)
        .samples
        .sample
        .offset(colorFramesOutputSoFar.wrapping_sub(1) as isize))
    .sync
}
unsafe extern "C" fn avifGetErrorForItemCategory(itemCategory: avifItemCategory) -> avifResult {
    if itemCategory == AVIF_ITEM_GAIN_MAP {
        return AVIF_RESULT_ENCODE_GAIN_MAP_FAILED;
    }
    if itemCategory == AVIF_ITEM_SAMPLE_TRANSFORM
        || itemCategory >= AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR
            && itemCategory
                <= (AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
                    + (AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
                        - AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR as i32)
                    - 1) as u32
    {
        return AVIF_RESULT_ENCODE_SAMPLE_TRANSFORM_FAILED;
    }
    ((if avifIsAlpha(itemCategory) != 0 {
        AVIF_RESULT_ENCODE_ALPHA_FAILED as i32
    } else {
        AVIF_RESULT_ENCODE_COLOR_FAILED as i32
    }) as avifResult)
}
unsafe extern "C" fn avifGridWidth(
    gridCols: u32,
    firstCell: *const avifImage,
    bottomRightCell: *const avifImage,
) -> u32 {
    gridCols
        .wrapping_sub(1)
        .wrapping_mul((*firstCell).width)
        .wrapping_add((*bottomRightCell).width)
}
unsafe extern "C" fn avifGridHeight(
    gridRows: u32,
    firstCell: *const avifImage,
    bottomRightCell: *const avifImage,
) -> u32 {
    gridRows
        .wrapping_sub(1)
        .wrapping_mul((*firstCell).height)
        .wrapping_add((*bottomRightCell).height)
}
unsafe extern "C" fn avifValidateGrid(
    gridCols: u32,
    gridRows: u32,
    cellImages: *const *const avifImage,
    validateGainMap: avifBool,
    diag: *mut avifDiagnostics,
) -> avifResult {
    let cellCount: u32 = gridCols.wrapping_mul(gridRows);
    let mut firstCell: *const avifImage = *cellImages;
    let mut bottomRightCell: *const avifImage =
        *cellImages.offset(cellCount.wrapping_sub(1) as isize);
    if validateGainMap != 0 {
        if !(!(*firstCell).gainMap.is_null() && !((*(*firstCell).gainMap).image).is_null()) {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        firstCell = (*(*firstCell).gainMap).image;
        if !(!(*bottomRightCell).gainMap.is_null()
            && !((*(*bottomRightCell).gainMap).image).is_null())
        {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        bottomRightCell = (*(*bottomRightCell).gainMap).image;
    }
    let tileWidth: u32 = (*firstCell).width;
    let tileHeight: u32 = (*firstCell).height;
    if tileWidth > 65536 || tileHeight > 65536 {
        avifDiagnosticsPrintf(
            diag,
            c"the first %s cell has invalid dimensions for AV1 and AV2: %ux%u".as_ptr(),
            if validateGainMap != 0 {
                c"gain map".as_ptr()
            } else {
                c"image".as_ptr()
            },
            tileWidth,
            tileHeight,
        );
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    let mut cellIndex: u32 = 0;
    while cellIndex < cellCount {
        let mut cellImage: *const avifImage = *cellImages.offset(cellIndex as isize);
        if validateGainMap != 0 {
            if !(!(*cellImage).gainMap.is_null() && !((*(*cellImage).gainMap).image).is_null()) {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            cellImage = (*(*cellImage).gainMap).image;
        }
        let expectedCellWidth: u32 = if cellIndex.wrapping_add(1).wrapping_rem(gridCols) != 0 {
            tileWidth
        } else {
            (*bottomRightCell).width
        };
        let expectedCellHeight: u32 = if cellIndex < cellCount.wrapping_sub(gridCols) {
            tileHeight
        } else {
            (*bottomRightCell).height
        };
        if (*cellImage).width != expectedCellWidth || (*cellImage).height != expectedCellHeight {
            avifDiagnosticsPrintf(
                diag,
                c"%s cell %u has invalid dimensions: expected %ux%u found %ux%u".as_ptr(),
                if validateGainMap != 0 {
                    c"gain map".as_ptr()
                } else {
                    c"image".as_ptr()
                },
                cellIndex,
                expectedCellWidth,
                expectedCellHeight,
                (*cellImage).width,
                (*cellImage).height,
            );
            return AVIF_RESULT_INVALID_IMAGE_GRID;
        }
        if (*cellImage).depth != (*firstCell).depth
            || (*cellImage).yuvFormat != (*firstCell).yuvFormat
            || (*cellImage).yuvRange != (*firstCell).yuvRange
            || (*cellImage).colorPrimaries as i32 != (*firstCell).colorPrimaries as i32
            || (*cellImage).transferCharacteristics as i32
                != (*firstCell).transferCharacteristics as i32
            || (*cellImage).matrixCoefficients as i32 != (*firstCell).matrixCoefficients as i32
            || !(*cellImage).alphaPlane.is_null() as i32
                != !(*firstCell).alphaPlane.is_null() as i32
            || (*cellImage).alphaPremultiplied != (*firstCell).alphaPremultiplied
        {
            avifDiagnosticsPrintf(
                diag,
                c"all grid cells should have the same value for: depth, yuvFormat, yuvRange, colorPrimaries, transferCharacteristics, matrixCoefficients, alphaPlane presence, alphaPremultiplied".as_ptr(),
            );
            return AVIF_RESULT_INVALID_IMAGE_GRID;
        }
        if (*cellImage).matrixCoefficients as i32 == AVIF_MATRIX_COEFFICIENTS_IDENTITY as i32
            && (*cellImage).yuvFormat != AVIF_PIXEL_FORMAT_YUV444
        {
            avifDiagnosticsPrintf(
                diag,
                c"subsampling must be 0 (4:4:4) with identity matrix coefficients".as_ptr(),
            );
            return AVIF_RESULT_INVALID_ARGUMENT;
        }
        if (*cellImage).yuvPlanes[AVIF_CHAN_Y as i32 as usize].is_null() {
            return AVIF_RESULT_NO_CONTENT;
        }
        cellIndex = cellIndex.wrapping_add(1);
    }
    if (*bottomRightCell).width > tileWidth || (*bottomRightCell).height > tileHeight {
        avifDiagnosticsPrintf(
            diag,
            c"the last %s cell can be smaller but not larger than the other cells which are %ux%u, found %ux%u".as_ptr(),
            if validateGainMap != 0 {
                c"gain map".as_ptr()
            } else {
                c"image".as_ptr()
            },
            tileWidth,
            tileHeight,
            (*bottomRightCell).width,
            (*bottomRightCell).height,
        );
        return AVIF_RESULT_INVALID_IMAGE_GRID;
    }
    let gridWidth: u32 = avifGridWidth(gridCols, firstCell, bottomRightCell);
    let gridHeight: u32 = avifGridHeight(gridRows, firstCell, bottomRightCell);
    if cellCount > 1
        && avifAreGridDimensionsValid(
            (*firstCell).yuvFormat,
            gridWidth,
            gridHeight,
            tileWidth,
            tileHeight,
            diag,
        ) == 0
    {
        return AVIF_RESULT_INVALID_IMAGE_GRID;
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifEncoderAddImageInternal(
    encoder: *mut avifEncoder,
    gridCols: u32,
    gridRows: u32,
    cellImages: *const *const avifImage,
    mut durationInTimescales: u64,
    mut addImageFlags: avifAddImageFlags,
) -> avifResult {
    if avifCodecName((*encoder).codecChoice, AVIF_CODEC_FLAG_CAN_ENCODE).is_null() {
        return AVIF_RESULT_NO_CODEC_AVAILABLE;
    }
    if (*encoder).extraLayerCount >= AVIF_MAX_AV1_LAYER_COUNT as u32 {
        avifDiagnosticsPrintf(
            &mut (*encoder).diag as *mut avifDiagnostics,
            c"extraLayerCount [%u] must be less than %d".as_ptr(),
            (*encoder).extraLayerCount,
            AVIF_MAX_AV1_LAYER_COUNT,
        );
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    let cellCount: u32 = gridCols.wrapping_mul(gridRows);
    if cellCount == 0 {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    let firstCell: *const avifImage = *cellImages;
    let bottomRightCell: *const avifImage = *cellImages.offset(cellCount.wrapping_sub(1) as isize);
    if !((*firstCell).depth == 8
        || (*firstCell).depth == 10
        || (*firstCell).depth == 12
        || (*firstCell).depth == 16
            && (*encoder).sampleTransformRecipe != AVIF_SAMPLE_TRANSFORM_NONE)
    {
        return AVIF_RESULT_UNSUPPORTED_DEPTH;
    }
    if ((*firstCell).yuvFormat == AVIF_PIXEL_FORMAT_NONE) {
        return AVIF_RESULT_NO_YUV_FORMAT_SELECTED;
    }
    if (*firstCell).width == 0
        || (*firstCell).height == 0
        || (*bottomRightCell).width == 0
        || (*bottomRightCell).height == 0
    {
        return AVIF_RESULT_NO_CONTENT;
    }
    let result__: avifResult = avifEncoderValidateSize(encoder, gridCols, gridRows, firstCell);
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    let result___0: avifResult =
        avifValidateGrid(gridCols, gridRows, cellImages, 0, &mut (*encoder).diag);
    if result___0 != AVIF_RESULT_OK {
        return result___0;
    }
    let hasGainMap: avifBool =
        (!(*firstCell).gainMap.is_null() && !((*(*firstCell).gainMap).image).is_null()) as i32;
    let mut cellIndex: u32 = 0;
    while cellIndex < cellCount {
        let cellImage: *const avifImage = *cellImages.offset(cellIndex as isize);
        let cellHasGainMap: avifBool =
            (!(*cellImage).gainMap.is_null() && !((*(*cellImage).gainMap).image).is_null()) as i32;
        if cellHasGainMap != hasGainMap {
            avifDiagnosticsPrintf(
                &mut (*encoder).diag as *mut avifDiagnostics,
                c"cells should either all have a gain map image, or none of them should, found a mix".as_ptr(),
            );
            return AVIF_RESULT_INVALID_IMAGE_GRID;
        }
        if hasGainMap != 0 {
            if avifSameGainMapAltMetadata((*firstCell).gainMap, (*cellImage).gainMap) == 0 {
                avifDiagnosticsPrintf(
                    &mut (*encoder).diag as *mut avifDiagnostics,
                    c"all cells should have the same alternate image metadata in the gain map"
                        .as_ptr(),
                );
                return AVIF_RESULT_INVALID_IMAGE_GRID;
            }
            if avifSameGainMapMetadata((*firstCell).gainMap, (*cellImage).gainMap) == 0 {
                avifDiagnosticsPrintf(
                    &mut (*encoder).diag as *mut avifDiagnostics,
                    c"all cells should have the same gain map metadata".as_ptr(),
                );
                return AVIF_RESULT_INVALID_IMAGE_GRID;
            }
        }
        cellIndex = cellIndex.wrapping_add(1);
    }
    if hasGainMap != 0 {
        if !((*(*(*firstCell).gainMap).image).depth == 8
            || (*(*(*firstCell).gainMap).image).depth == 10
            || (*(*(*firstCell).gainMap).image).depth == 12)
        {
            return AVIF_RESULT_UNSUPPORTED_DEPTH;
        }
        if ((*(*(*firstCell).gainMap).image).yuvFormat == AVIF_PIXEL_FORMAT_NONE) {
            return AVIF_RESULT_NO_YUV_FORMAT_SELECTED;
        }
        let result___1: avifResult =
            avifValidateGrid(gridCols, gridRows, cellImages, 1, &mut (*encoder).diag);
        if result___1 != AVIF_RESULT_OK {
            return result___1;
        }
        if (*(*(*firstCell).gainMap).image).colorPrimaries as i32
            != AVIF_COLOR_PRIMARIES_UNSPECIFIED as i32
            || (*(*(*firstCell).gainMap).image).transferCharacteristics as i32
                != AVIF_TRANSFER_CHARACTERISTICS_UNSPECIFIED as i32
        {
            avifDiagnosticsPrintf(
                &mut (*encoder).diag as *mut avifDiagnostics,
                c"the gain map image must have colorPrimaries = 2 and transferCharacteristics = 2"
                    .as_ptr(),
            );
            return AVIF_RESULT_INVALID_ARGUMENT;
        }
    }
    if (*(*encoder).data).singleImage != 0 {
        return AVIF_RESULT_ENCODE_COLOR_FAILED;
    }
    if addImageFlags & AVIF_ADD_IMAGE_FLAG_SINGLE != 0 {
        (*(*encoder).data).singleImage = AVIF_TRUE;
        if (*encoder).extraLayerCount > 0 {
            return AVIF_RESULT_INVALID_ARGUMENT;
        }
        if (*(*encoder).data).items.count > 0 {
            return AVIF_RESULT_INVALID_ARGUMENT;
        }
    }
    let codecType: avifCodecType = avifEncoderGetCodecType(encoder);
    match codecType {
        1 => {
            (*(*encoder).data).imageItemType = c"av01".as_ptr();
            (*(*encoder).data).configPropName = c"av1C".as_ptr();
        }
        _ => return AVIF_RESULT_NO_CODEC_AVAILABLE,
    }
    (*(*encoder).data).quality = avifGetQuality(
        (*encoder).quality,
        (*encoder).minQuantizer,
        (*encoder).maxQuantizer,
    );
    if (*encoder).qualityAlpha == AVIF_QUALITY_DEFAULT
        && (*encoder).minQuantizerAlpha == AVIF_QUANTIZER_BEST_QUALITY
        && (*encoder).maxQuantizerAlpha == AVIF_QUANTIZER_WORST_QUALITY
    {
        (*(*encoder).data).qualityAlpha = (*(*encoder).data).quality;
    } else {
        (*(*encoder).data).qualityAlpha = avifGetQuality(
            (*encoder).qualityAlpha,
            (*encoder).minQuantizerAlpha,
            (*encoder).maxQuantizerAlpha,
        );
    }
    if (*encoder).qualityGainMap == AVIF_QUALITY_DEFAULT {
        (*(*encoder).data).qualityGainMap = (*(*encoder).data).quality;
    } else {
        (*(*encoder).data).qualityGainMap = avifGetQuality(
            (*encoder).qualityGainMap,
            AVIF_QUANTIZER_BEST_QUALITY,
            AVIF_QUANTIZER_WORST_QUALITY,
        );
    }
    (*(*encoder).data).tileRowsLog2 = if (*encoder).tileRowsLog2 < 0 {
        0
    } else if (6) < (*encoder).tileRowsLog2 {
        6
    } else {
        (*encoder).tileRowsLog2
    };
    (*(*encoder).data).tileColsLog2 = if (*encoder).tileColsLog2 < 0 {
        0
    } else if (6) < (*encoder).tileColsLog2 {
        6
    } else {
        (*encoder).tileColsLog2
    };
    if (*encoder).autoTiling != 0 {
        let threads: i32 = 8;
        avifSetTileConfiguration(
            threads,
            (*firstCell).width,
            (*firstCell).height,
            &mut (*(*encoder).data).tileRowsLog2,
            &mut (*(*encoder).data).tileColsLog2,
        );
    }
    let mut encoderChanges: avifEncoderChanges = 0;
    if avifEncoderDetectChanges(encoder, &mut encoderChanges) == 0 {
        return AVIF_RESULT_CANNOT_CHANGE_SETTING;
    }
    avifEncoderBackupSettings(encoder);
    if durationInTimescales == 0 {
        durationInTimescales = 1;
    }
    if (*(*encoder).data).items.count == 0 {
        let result___2: avifResult = avifImageCopy((*(*encoder).data).imageMetadata, firstCell, 0);
        if result___2 != AVIF_RESULT_OK {
            return result___2;
        }
        if avifEncoderSizeIsSet(encoder) != 0 {
            (*(*(*encoder).data).imageMetadata).width = (*encoder).width;
            (*(*(*encoder).data).imageMetadata).height = (*encoder).height;
        }
        let gridWidth: u32 = avifGridWidth(gridCols, firstCell, bottomRightCell);
        let gridHeight: u32 = avifGridHeight(gridRows, firstCell, bottomRightCell);
        if hasGainMap != 0 {
            let result___3: avifResult = avifImageCopyAltImageMetadata(
                (*(*encoder).data).altImageMetadata,
                (*(*encoder).data).imageMetadata,
                gridWidth,
                gridHeight,
            );
            if result___3 != AVIF_RESULT_OK {
                return result___3;
            }
        }
        let mut colorItemID: u32 = 0;
        let result___4: avifResult = avifEncoderAddImageItems(
            encoder,
            gridCols,
            gridRows,
            gridWidth,
            gridHeight,
            AVIF_ITEM_COLOR,
            &mut colorItemID,
        );
        if result___4 != AVIF_RESULT_OK {
            return result___4;
        }
        (*(*encoder).data).primaryItemID = colorItemID;
        (*(*encoder).data).alphaPresent = !(*firstCell).alphaPlane.is_null() as i32 as avifBool;
        if (*(*encoder).data).alphaPresent != 0 && addImageFlags & AVIF_ADD_IMAGE_FLAG_SINGLE != 0 {
            (*(*encoder).data).alphaPresent = AVIF_FALSE;
            let mut cellIndex_0: u32 = 0;
            while cellIndex_0 < cellCount {
                let cellImage_0: *const avifImage = *cellImages.offset(cellIndex_0 as isize);
                if avifImageIsOpaque(cellImage_0) == 0 {
                    (*(*encoder).data).alphaPresent = AVIF_TRUE;
                    break;
                } else {
                    cellIndex_0 = cellIndex_0.wrapping_add(1);
                }
            }
        }
        if (*(*encoder).data).alphaPresent != 0 {
            let mut alphaItemID: u32 = 0;
            let result___5: avifResult = avifEncoderAddImageItems(
                encoder,
                gridCols,
                gridRows,
                gridWidth,
                gridHeight,
                AVIF_ITEM_ALPHA,
                &mut alphaItemID,
            );
            if result___5 != AVIF_RESULT_OK {
                return result___5;
            }
            let alphaItem: *mut avifEncoderItem =
                avifEncoderDataFindItemByID((*encoder).data as *mut avifEncoderData, alphaItemID);
            if alphaItem.is_null() {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            (*alphaItem).irefType = c"auxl".as_ptr();
            (*alphaItem).irefToID = colorItemID;
            if (*(*(*encoder).data).imageMetadata).alphaPremultiplied != 0 {
                let colorItem: *mut avifEncoderItem = avifEncoderDataFindItemByID(
                    (*encoder).data as *mut avifEncoderData,
                    colorItemID,
                );
                if colorItem.is_null() {
                    return AVIF_RESULT_INTERNAL_ERROR;
                }
                (*colorItem).irefType = c"prem".as_ptr();
                (*colorItem).irefToID = alphaItemID;
            }
        }
        if !(*firstCell).gainMap.is_null() && !((*(*firstCell).gainMap).image).is_null() {
            let mut toneMappedItem: *mut avifEncoderItem = core::ptr::null_mut();
            let result___6: avifResult = avifEncoderDataCreateItem(
                (*encoder).data as *mut avifEncoderData,
                c"tmap".as_ptr(),
                core::ptr::addr_of!(infeNameGainMap).cast::<core::ffi::c_char>(),
                strlen(core::ptr::addr_of!(infeNameGainMap).cast::<core::ffi::c_char>())
                    .wrapping_add(1),
                0,
                &mut toneMappedItem,
            );
            if result___6 != AVIF_RESULT_OK {
                return result___6;
            }
            let result___7: avifResult = avifWriteToneMappedImagePayload(
                &mut (*toneMappedItem).metadataPayload,
                (*firstCell).gainMap,
                &mut (*encoder).diag,
            );
            if result___7 != AVIF_RESULT_OK {
                return result___7;
            }
            (*toneMappedItem).itemCategory = AVIF_ITEM_COLOR;
            let toneMappedItemID: u32 = (*toneMappedItem).id;
            if ((*(*encoder).data).alternativeItemIDs.count != 0) {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            let mut alternativeItemID: *mut u32 = avifArrayPush(
                &mut (*(*encoder).data).alternativeItemIDs as *mut avifEncoderItemIdArray
                    as *mut core::ffi::c_void,
            ) as *mut u32;
            if alternativeItemID.is_null() {
                return AVIF_RESULT_OUT_OF_MEMORY;
            }
            *alternativeItemID = toneMappedItemID;
            alternativeItemID = avifArrayPush(
                &mut (*(*encoder).data).alternativeItemIDs as *mut avifEncoderItemIdArray
                    as *mut core::ffi::c_void,
            ) as *mut u32;
            if alternativeItemID.is_null() {
                return AVIF_RESULT_OUT_OF_MEMORY;
            }
            *alternativeItemID = colorItemID;
            let gainMapGridWidth: u32 = avifGridWidth(
                gridCols,
                (*(**cellImages).gainMap).image,
                (*(**cellImages.offset(gridCols.wrapping_mul(gridRows).wrapping_sub(1) as isize))
                    .gainMap)
                    .image,
            );
            let gainMapGridHeight: u32 = avifGridHeight(
                gridRows,
                (*(**cellImages).gainMap).image,
                (*(**cellImages.offset(gridCols.wrapping_mul(gridRows).wrapping_sub(1) as isize))
                    .gainMap)
                    .image,
            );
            let mut gainMapItemID: u32 = 0;
            let result___8: avifResult = avifEncoderAddImageItems(
                encoder,
                gridCols,
                gridRows,
                gainMapGridWidth,
                gainMapGridHeight,
                AVIF_ITEM_GAIN_MAP,
                &mut gainMapItemID,
            );
            if result___8 != AVIF_RESULT_OK {
                return result___8;
            }
            let gainMapItem: *mut avifEncoderItem =
                avifEncoderDataFindItemByID((*encoder).data as *mut avifEncoderData, gainMapItemID);
            if gainMapItem.is_null() {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            (*gainMapItem).hiddenImage = AVIF_TRUE;
            if (colorItemID >= gainMapItemID) {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            let colorItem_0: *mut avifEncoderItem =
                avifEncoderDataFindItemByID((*encoder).data as *mut avifEncoderData, colorItemID);
            if colorItem_0.is_null() {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            if ((*colorItem_0).dimgFromID != 0) {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            (*colorItem_0).dimgFromID = toneMappedItemID;
            (*gainMapItem).dimgFromID = toneMappedItemID;
        }
        if (*encoder).sampleTransformRecipe == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_8B_8B
            || (*encoder).sampleTransformRecipe == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_4B
            || (*encoder).sampleTransformRecipe
                == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_8B_OVERLAP_4B
        {
            if ((*firstCell).depth != 16) {
                return AVIF_RESULT_NOT_IMPLEMENTED;
            }
            if !(*firstCell).gainMap.is_null() {
                return AVIF_RESULT_NOT_IMPLEMENTED;
            }
            let result___9: avifResult = avifEncoderCreateBitDepthExtensionItems(
                encoder,
                gridCols,
                gridRows,
                gridWidth,
                gridHeight,
                colorItemID,
            );
            if result___9 != AVIF_RESULT_OK {
                return result___9;
            }
        } else if ((*encoder).sampleTransformRecipe != AVIF_SAMPLE_TRANSFORM_NONE) {
            return AVIF_RESULT_NOT_IMPLEMENTED;
        }
        if (*firstCell).exif.size > 0 {
            let result: avifResult = avifEncoderDataCreateExifItem(
                (*encoder).data as *mut avifEncoderData,
                &(*firstCell).exif,
            );
            if result != AVIF_RESULT_OK {
                return result;
            }
        }
        if (*firstCell).xmp.size > 0 {
            let result_0: avifResult = avifEncoderDataCreateXMPItem(
                (*encoder).data as *mut avifEncoderData,
                &(*firstCell).xmp,
            );
            if result_0 != AVIF_RESULT_OK {
                return result_0;
            }
        }
    } else {
        if hasGainMap != 0 {
            avifDiagnosticsPrintf(
                &mut (*encoder).diag as *mut avifDiagnostics,
                c"gain maps are not supported for image sequences or layered images".as_ptr(),
            );
            return AVIF_RESULT_NOT_IMPLEMENTED;
        }
        let imageMetadata: *const avifImage = (*(*encoder).data).imageMetadata;
        if (*imageMetadata).depth != (*firstCell).depth
            || (*imageMetadata).yuvFormat != (*firstCell).yuvFormat
            || (*imageMetadata).yuvRange != (*firstCell).yuvRange
            || (*imageMetadata).yuvChromaSamplePosition != (*firstCell).yuvChromaSamplePosition
            || (*imageMetadata).colorPrimaries as i32 != (*firstCell).colorPrimaries as i32
            || (*imageMetadata).transferCharacteristics as i32
                != (*firstCell).transferCharacteristics as i32
            || (*imageMetadata).matrixCoefficients as i32 != (*firstCell).matrixCoefficients as i32
            || (*imageMetadata).alphaPremultiplied != (*firstCell).alphaPremultiplied
            || (*(*encoder).data).alphaPresent != 0 && (*firstCell).alphaPlane.is_null()
        {
            return AVIF_RESULT_INCOMPATIBLE_IMAGE;
        }
    }
    if (*(*encoder).data).frames.count == 1 {
        if ((*(*encoder).data).items.count <= 0) {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        let imageMetadata_0: *const avifImage = (*(*encoder).data).imageMetadata;
        if !((*imageMetadata_0).width <= 65535 && (*imageMetadata_0).height <= 65535) {
            return AVIF_RESULT_INVALID_ARGUMENT;
        }
    }
    let mut itemIndex: u32 = 0;
    while itemIndex < (*(*encoder).data).items.count {
        let item: *mut avifEncoderItem = (*(*encoder).data).items.item.offset(itemIndex as isize);
        if !(*item).codec.is_null() {
            let mut cellImage_1: *const avifImage = *cellImages.offset((*item).cellIndex as isize);
            let mut cellImagePlaceholder: *mut avifImage = core::ptr::null_mut();
            let mut firstCellImage: *const avifImage = firstCell;
            if (*item).itemCategory == AVIF_ITEM_GAIN_MAP {
                if !(!(*cellImage_1).gainMap.is_null()
                    && !((*(*cellImage_1).gainMap).image).is_null())
                {
                    return AVIF_RESULT_INTERNAL_ERROR;
                }
                cellImage_1 = (*(*cellImage_1).gainMap).image;
                if !(!(*firstCell).gainMap.is_null() && !((*(*firstCell).gainMap).image).is_null())
                {
                    return AVIF_RESULT_INTERNAL_ERROR;
                }
                firstCellImage = (*(*firstCell).gainMap).image;
            }
            if (*cellImage_1).width != (*firstCellImage).width
                || (*cellImage_1).height != (*firstCellImage).height
            {
                cellImagePlaceholder = avifImageCreateEmpty();
                if cellImagePlaceholder.is_null() {
                    return AVIF_RESULT_OUT_OF_MEMORY;
                }
                let result_1: avifResult = avifImageCopyAndPad(
                    cellImagePlaceholder,
                    cellImage_1,
                    (*firstCellImage).width,
                    (*firstCellImage).height,
                );
                if result_1 != AVIF_RESULT_OK {
                    avifImageDestroy(cellImagePlaceholder);
                    return result_1;
                }
                cellImage_1 = cellImagePlaceholder;
            }
            let isAlpha: avifBool = avifIsAlpha((*item).itemCategory);
            let mut quality: i32 = if isAlpha != 0 {
                (*(*encoder).data).qualityAlpha
            } else if (*item).itemCategory == AVIF_ITEM_GAIN_MAP {
                (*(*encoder).data).qualityGainMap
            } else {
                (*(*encoder).data).quality
            };
            let encoderMinQuantizer: *mut i32 = if isAlpha != 0 {
                &mut (*encoder).minQuantizerAlpha
            } else {
                &mut (*encoder).minQuantizer
            };
            let encoderMaxQuantizer: *mut i32 = if isAlpha != 0 {
                &mut (*encoder).maxQuantizerAlpha
            } else {
                &mut (*encoder).maxQuantizer
            };
            let originalMinQuantizer: i32 = *encoderMinQuantizer;
            let originalMaxQuantizer: i32 = *encoderMaxQuantizer;
            if (*encoder).sampleTransformRecipe != AVIF_SAMPLE_TRANSFORM_NONE {
                if ((*encoder).sampleTransformRecipe
                    == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_8B_8B
                    || (*encoder).sampleTransformRecipe
                        == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_4B)
                    && ((*item).itemCategory == AVIF_ITEM_COLOR
                        || (*item).itemCategory == AVIF_ITEM_ALPHA)
                {
                    quality = AVIF_QUALITY_LOSSLESS;
                    *encoderMinQuantizer = AVIF_QUANTIZER_LOSSLESS;
                    *encoderMaxQuantizer = AVIF_QUANTIZER_LOSSLESS;
                    avifEncoderDetectChanges(encoder, &mut encoderChanges) == 0;
                }
                let itemWillBeEncodedLosslessly: avifBool =
                    (quality == AVIF_QUALITY_LOSSLESS) as i32;
                let mut sampleTransformedImage: *mut avifImage = core::ptr::null_mut();
                if !cellImagePlaceholder.is_null() {
                    avifImageDestroy(cellImagePlaceholder);
                    cellImagePlaceholder = core::ptr::null_mut();
                }
                let result___10: avifResult = avifEncoderCreateBitDepthExtensionImage(
                    encoder,
                    item,
                    itemWillBeEncodedLosslessly,
                    cellImage_1,
                    &mut sampleTransformedImage,
                );
                if result___10 != AVIF_RESULT_OK {
                    return result___10;
                }
                cellImagePlaceholder = sampleTransformedImage;
                cellImage_1 = cellImagePlaceholder;
            }
            let mut encodeResult: avifResult = (*(*item).codec)
                .encodeImage
                .expect("non-null function pointer")(
                (*item).codec as *mut avifCodec,
                encoder,
                cellImage_1,
                isAlpha,
                (*(*encoder).data).tileRowsLog2,
                (*(*encoder).data).tileColsLog2,
                quality,
                encoderChanges,
                (*(*encoder).data).alphaPresent,
                addImageFlags,
                (*item).encodeOutput,
            );
            if *encoderMinQuantizer != originalMinQuantizer
                || *encoderMaxQuantizer != originalMaxQuantizer
            {
                avifEncoderBackupSettings(encoder);
                *encoderMinQuantizer = originalMinQuantizer;
                *encoderMaxQuantizer = originalMaxQuantizer;
            }
            if !cellImagePlaceholder.is_null() {
                avifImageDestroy(cellImagePlaceholder);
            }
            if encodeResult == AVIF_RESULT_UNKNOWN_ERROR {
                encodeResult = avifGetErrorForItemCategory((*item).itemCategory);
            }
            let result___11: avifResult = encodeResult;
            if result___11 != AVIF_RESULT_OK {
                return result___11;
            }
            if itemIndex == 0
                && avifEncoderDataShouldForceKeyframeForAlpha((*encoder).data, item, addImageFlags)
                    != 0
            {
                addImageFlags |= AVIF_ADD_IMAGE_FLAG_FORCE_KEYFRAME;
            }
        }
        itemIndex = itemIndex.wrapping_add(1);
    }
    let frame: *mut avifEncoderFrame = avifArrayPush(
        &mut (*(*encoder).data).frames as *mut avifEncoderFrameArray as *mut core::ffi::c_void,
    ) as *mut avifEncoderFrame;
    if frame.is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    (*frame).durationInTimescales = durationInTimescales;
    avifCodecSpecificOptionsClear((*encoder).csOptions as *mut avifCodecSpecificOptions);
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifEncoderAddImage")]
pub unsafe extern "C" fn avifEncoderAddImage(
    encoder: *mut avifEncoder,
    mut image: *const avifImage,
    durationInTimescales: u64,
    addImageFlags: avifAddImageFlags,
) -> avifResult {
    avifDiagnosticsClearError(&mut (*encoder).diag);
    avifEncoderAddImageInternal(encoder, 1, 1, &image, durationInTimescales, addImageFlags)
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifEncoderAddImageGrid"
)]
pub unsafe extern "C" fn avifEncoderAddImageGrid(
    encoder: *mut avifEncoder,
    gridCols: u32,
    gridRows: u32,
    cellImages: *const *const avifImage,
    mut addImageFlags: avifAddImageFlags,
) -> avifResult {
    avifDiagnosticsClearError(&mut (*encoder).diag);
    if gridCols == 0
        || gridCols > 256
        || gridRows == 0
        || gridRows > 256
        || gridCols.wrapping_mul(gridRows) > 65535
    {
        return AVIF_RESULT_INVALID_IMAGE_GRID;
    }
    if gridCols.wrapping_mul(gridRows) > 65535 {
        avifDiagnosticsPrintf(
            &mut (*encoder).diag as *mut avifDiagnostics,
            c"avifEncoderAddImageGrid() failed because a grid cannot have more than 65535 cells due to the 16-bit 'dimg' reference_count field (%u columns x %u rows)".as_ptr(),
            gridCols,
            gridRows,
        );
        return AVIF_RESULT_INVALID_IMAGE_GRID;
    }
    if (*encoder).extraLayerCount == 0 {
        addImageFlags |= AVIF_ADD_IMAGE_FLAG_SINGLE;
    }
    avifEncoderAddImageInternal(encoder, gridCols, gridRows, cellImages, 1, addImageFlags)
}
unsafe extern "C" fn avifEncoderFindExistingChunk(
    s: *mut avifRWStream,
    mdatStartOffset: usize,
    data: *const u8,
    size: usize,
) -> usize {
    let mdatCurrentOffset: usize = avifRWStreamOffset(s);
    let mdatSearchSize: usize = mdatCurrentOffset.wrapping_sub(mdatStartOffset);
    if mdatSearchSize < size {
        return 0;
    }
    let mdatEndSearchOffset: usize = mdatCurrentOffset.wrapping_sub(size);
    let mut searchOffset: usize = mdatStartOffset;
    while searchOffset <= mdatEndSearchOffset {
        if memcmp(
            data as *const core::ffi::c_void,
            (*(*s).raw).data.add(searchOffset) as *const core::ffi::c_void,
            size,
        ) == 0
        {
            return searchOffset;
        }
        searchOffset = searchOffset.wrapping_add(1);
    }
    0
}
unsafe extern "C" fn avifEncoderWriteMediaDataBox(
    encoder: *mut avifEncoder,
    s: *mut avifRWStream,
    layeredColorItems: *mut avifEncoderItemReferenceArray,
    layeredAlphaItems: *mut avifEncoderItemReferenceArray,
) -> avifResult {
    (*encoder).ioStats.colorOBUSize = 0;
    (*encoder).ioStats.alphaOBUSize = 0;
    (*(*encoder).data).gainMapSizeBytes = 0;
    let mut mdat: avifBoxMarker = 0;
    let result__: avifResult = avifRWStreamWriteBox(s, c"mdat".as_ptr(), 0, &mut mdat);
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    let mdatStartOffset: usize = avifRWStreamOffset(s);
    let mut itemPasses: u32 = 0;
    while itemPasses < 3 {
        let metadataPass: avifBool = (itemPasses == 0) as i32;
        let alphaAndGainMapPass: avifBool = (itemPasses == 1) as i32;
        let mut itemIndex: u32 = 0;
        while itemIndex < (*(*encoder).data).items.count {
            let item: *mut avifEncoderItem =
                (*(*encoder).data).items.item.offset(itemIndex as isize);
            if !((*item).metadataPayload.size == 0 && (*(*item).encodeOutput).samples.count == 0) {
                let isMetadata: avifBool = (memcmp(
                    (*item).type_0.as_mut_ptr() as *const core::ffi::c_void,
                    c"mime".as_ptr() as *const core::ffi::c_void,
                    4,
                ) == 0
                    || memcmp(
                        (*item).type_0.as_mut_ptr() as *const core::ffi::c_void,
                        c"Exif".as_ptr() as *const core::ffi::c_void,
                        4,
                    ) == 0
                    || memcmp(
                        (*item).type_0.as_mut_ptr() as *const core::ffi::c_void,
                        c"tmap".as_ptr() as *const core::ffi::c_void,
                        4,
                    ) == 0) as i32;
                if (metadataPass == isMetadata) {
                    let isAlpha: avifBool = avifIsAlpha((*item).itemCategory);
                    let isAlphaOrGainMap: avifBool =
                        (isAlpha != 0 || (*item).itemCategory == AVIF_ITEM_GAIN_MAP) as i32;
                    if (alphaAndGainMapPass == isAlphaOrGainMap) {
                        if (*encoder).extraLayerCount > 0
                            && (*(*item).encodeOutput).samples.count > 0
                        {
                            if ((*(*item).encodeOutput).samples.count != (*item).mdatFixups.count) {
                                return AVIF_RESULT_INTERNAL_ERROR;
                            }
                            let ref_0: *mut avifEncoderItemReference = avifArrayPush(
                                (if isAlpha != 0 {
                                    layeredAlphaItems
                                } else {
                                    layeredColorItems
                                }) as *mut core::ffi::c_void,
                            )
                                as *mut avifEncoderItemReference;
                            if ref_0.is_null() {
                                return AVIF_RESULT_OUT_OF_MEMORY;
                            }
                            *ref_0 = item;
                        } else {
                            let mut chunkOffset: usize = 0;
                            if (*(*item).encodeOutput).samples.count == 1 {
                                let sample: *mut avifEncodeSample =
                                    &mut *((*(*item).encodeOutput).samples.sample)
                                        as *mut avifEncodeSample;
                                chunkOffset = avifEncoderFindExistingChunk(
                                    s,
                                    mdatStartOffset,
                                    (*sample).data.data,
                                    (*sample).data.size,
                                );
                            } else if (*(*item).encodeOutput).samples.count == 0 {
                                chunkOffset = avifEncoderFindExistingChunk(
                                    s,
                                    mdatStartOffset,
                                    (*item).metadataPayload.data,
                                    (*item).metadataPayload.size,
                                );
                            }
                            if chunkOffset == 0 {
                                chunkOffset = avifRWStreamOffset(s);
                                if (*(*item).encodeOutput).samples.count > 0 {
                                    let mut sampleIndex: u32 = 0;
                                    while sampleIndex < (*(*item).encodeOutput).samples.count {
                                        let sample_0: *mut avifEncodeSample = (*(*item)
                                            .encodeOutput)
                                            .samples
                                            .sample
                                            .offset(sampleIndex as isize);
                                        let result___0: avifResult = avifRWStreamWrite(
                                            s,
                                            (*sample_0).data.data as *const core::ffi::c_void,
                                            (*sample_0).data.size,
                                        );
                                        if result___0 != AVIF_RESULT_OK {
                                            return result___0;
                                        }
                                        if isAlpha != 0 {
                                            (*encoder).ioStats.alphaOBUSize = (*encoder)
                                                .ioStats
                                                .alphaOBUSize
                                                .wrapping_add((*sample_0).data.size);
                                        } else if (*item).itemCategory == AVIF_ITEM_COLOR {
                                            (*encoder).ioStats.colorOBUSize = (*encoder)
                                                .ioStats
                                                .colorOBUSize
                                                .wrapping_add((*sample_0).data.size);
                                        } else if (*item).itemCategory == AVIF_ITEM_GAIN_MAP {
                                            (*(*encoder).data).gainMapSizeBytes = (*(*encoder)
                                                .data)
                                                .gainMapSizeBytes
                                                .wrapping_add((*sample_0).data.size);
                                        }
                                        sampleIndex = sampleIndex.wrapping_add(1);
                                    }
                                } else {
                                    let result___1: avifResult = avifRWStreamWrite(
                                        s,
                                        (*item).metadataPayload.data as *const core::ffi::c_void,
                                        (*item).metadataPayload.size,
                                    );
                                    if result___1 != AVIF_RESULT_OK {
                                        return result___1;
                                    }
                                }
                            }
                            let mut fixupIndex: u32 = 0;
                            while fixupIndex < (*item).mdatFixups.count {
                                let fixup: *mut avifOffsetFixup =
                                    (*item).mdatFixups.fixup.offset(fixupIndex as isize);
                                let prevOffset: usize = avifRWStreamOffset(s);
                                avifRWStreamSetOffset(s, (*fixup).offset);
                                let result___2: avifResult =
                                    avifRWStreamWriteU32(s, chunkOffset as u32) as avifResult;
                                if result___2 != AVIF_RESULT_OK {
                                    return result___2;
                                }
                                avifRWStreamSetOffset(s, prevOffset);
                                fixupIndex = fixupIndex.wrapping_add(1);
                            }
                        }
                    }
                }
            }
            itemIndex = itemIndex.wrapping_add(1);
        }
        itemPasses = itemPasses.wrapping_add(1);
    }
    let layeredItemCount: u32 = if (*layeredColorItems).count > (*layeredAlphaItems).count {
        (*layeredColorItems).count
    } else {
        (*layeredAlphaItems).count
    };
    if layeredItemCount > 0 {
        let mut hasMoreSample: avifBool = 0;
        let mut layerIndex: u32 = 0;
        loop {
            hasMoreSample = AVIF_FALSE;
            let mut itemIndex_0: u32 = 0;
            while itemIndex_0 < layeredItemCount {
                let mut samplePass: i32 = 0;
                while samplePass < 2 {
                    let currentItems: *mut avifEncoderItemReferenceArray = if samplePass == 0 {
                        layeredAlphaItems
                    } else {
                        layeredColorItems
                    };
                    if (itemIndex_0 < (*currentItems).count) {
                        let item_0: *mut avifEncoderItem =
                            *(*currentItems).ref_0.offset(itemIndex_0 as isize);
                        if ((*(*item_0).encodeOutput).samples.count > layerIndex) {
                            if (*(*item_0).encodeOutput).samples.count > layerIndex.wrapping_add(1)
                            {
                                hasMoreSample = AVIF_TRUE;
                            }
                            let data: *mut avifRWData = &mut (*(*(*item_0).encodeOutput)
                                .samples
                                .sample
                                .offset(layerIndex as isize))
                            .data;
                            let mut chunkOffset_0: usize = avifEncoderFindExistingChunk(
                                s,
                                mdatStartOffset,
                                (*data).data,
                                (*data).size,
                            );
                            if chunkOffset_0 == 0 {
                                chunkOffset_0 = avifRWStreamOffset(s);
                                let result___3: avifResult = avifRWStreamWrite(
                                    s,
                                    (*data).data as *const core::ffi::c_void,
                                    (*data).size,
                                );
                                if result___3 != AVIF_RESULT_OK {
                                    return result___3;
                                }
                                if samplePass == 0 {
                                    (*encoder).ioStats.alphaOBUSize =
                                        (*encoder).ioStats.alphaOBUSize.wrapping_add((*data).size);
                                } else {
                                    (*encoder).ioStats.colorOBUSize =
                                        (*encoder).ioStats.colorOBUSize.wrapping_add((*data).size);
                                }
                            }
                            let prevOffset_0: usize = avifRWStreamOffset(s);
                            avifRWStreamSetOffset(
                                s,
                                (*(*item_0).mdatFixups.fixup.offset(layerIndex as isize)).offset,
                            );
                            let result___4: avifResult =
                                avifRWStreamWriteU32(s, chunkOffset_0 as u32) as avifResult;
                            if result___4 != AVIF_RESULT_OK {
                                return result___4;
                            }
                            avifRWStreamSetOffset(s, prevOffset_0);
                        }
                    }
                    samplePass += 1;
                }
                itemIndex_0 = itemIndex_0.wrapping_add(1);
            }
            layerIndex = layerIndex.wrapping_add(1);
            if (hasMoreSample == 0) {
                break;
            }
        }
        if (layerIndex > 4) {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
    }
    let result___5: avifResult = avifRWStreamFinishBox(s, mdat);
    if result___5 != AVIF_RESULT_OK {
        return result___5;
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifWriteAltrGroup(
    s: *mut avifRWStream,
    groupID: u32,
    itemIDs: *const avifEncoderItemIdArray,
) -> avifResult {
    let mut grpl: avifBoxMarker = 0;
    let result__: avifResult = avifRWStreamWriteBox(s, c"grpl".as_ptr(), 0, &mut grpl);
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    let mut altr: avifBoxMarker = 0;
    let result___0: avifResult = avifRWStreamWriteFullBox(s, c"altr".as_ptr(), 0, 0, 0, &mut altr);
    if result___0 != AVIF_RESULT_OK {
        return result___0;
    }
    let result___1: avifResult = avifRWStreamWriteU32(s, groupID);
    if result___1 != AVIF_RESULT_OK {
        return result___1;
    }
    let result___2: avifResult = avifRWStreamWriteU32(s, (*itemIDs).count);
    if result___2 != AVIF_RESULT_OK {
        return result___2;
    }
    let mut i: u32 = 0;
    while i < (*itemIDs).count {
        let result___3: avifResult =
            avifRWStreamWriteU32(s, *(*itemIDs).itemID.offset(i as isize)) as avifResult;
        if result___3 != AVIF_RESULT_OK {
            return result___3;
        }
        i = i.wrapping_add(1);
    }
    let result___4: avifResult = avifRWStreamFinishBox(s, altr);
    if result___4 != AVIF_RESULT_OK {
        return result___4;
    }
    let result___5: avifResult = avifRWStreamFinishBox(s, grpl);
    if result___5 != AVIF_RESULT_OK {
        return result___5;
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifRWStreamWriteProperties(
    dedup: *mut avifItemPropertyDedup,
    s: *mut avifRWStream,
    encoder: *const avifEncoder,
    imageMetadata: *const avifImage,
    altImageMetadata: *const avifImage,
) -> avifResult {
    let mut current_block_335: u64;
    let mut itemIndex: u32 = 0;
    while itemIndex < (*(*encoder).data).items.count {
        let item: *mut avifEncoderItem = (*(*encoder).data).items.item.offset(itemIndex as isize);
        let isGrid: avifBool = ((*item).gridCols > 0) as i32;
        let mut hasIpmaToWrite: avifBool = (!(*item).codec.is_null() || isGrid != 0) as i32;
        let isToneMappedImage: avifBool = (memcmp(
            (*item).type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"tmap".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0) as i32;
        if isToneMappedImage != 0 {
            hasIpmaToWrite = AVIF_TRUE;
        }
        let isSampleTransformImage: avifBool = (memcmp(
            (*item).type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"sato".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0) as i32;
        if isSampleTransformImage != 0 {
            hasIpmaToWrite = AVIF_TRUE;
        }
        (*item).associations.count = 0;
        if (hasIpmaToWrite != 0) {
            if (*item).dimgFromID != 0 && (*item).extraLayerCount == 0 {
                let parentItem: *mut avifEncoderItem = avifEncoderDataFindItemByID(
                    (*encoder).data as *mut avifEncoderData,
                    (*item).dimgFromID,
                );
                if !parentItem.is_null()
                    && memcmp(
                        (*parentItem).type_0.as_mut_ptr() as *const core::ffi::c_void,
                        c"grid".as_ptr() as *const core::ffi::c_void,
                        4,
                    ) == 0
                {
                    let mut foundPreviousCell: avifBool = AVIF_FALSE;
                    let mut dedupIndex: u32 = 0;
                    while dedupIndex < itemIndex {
                        let dedupItem: *mut avifEncoderItem =
                            (*(*encoder).data).items.item.offset(dedupIndex as isize);
                        if (*item).dimgFromID == (*dedupItem).dimgFromID
                            && (*dedupItem).extraLayerCount == 0
                        {
                            (*item).associations.count = 0;
                            let mut associationIndex: u32 = 0;
                            while associationIndex < (*dedupItem).associations.count {
                                let association: *mut avifItemPropertyAssociation = avifArrayPush(
                                    &mut (*item).associations
                                        as *mut avifItemPropertyAssociationArray
                                        as *mut core::ffi::c_void,
                                )
                                    as *mut avifItemPropertyAssociation;
                                if association.is_null() {
                                    return AVIF_RESULT_OUT_OF_MEMORY;
                                }
                                *association = *(*dedupItem)
                                    .associations
                                    .association
                                    .offset(associationIndex as isize);
                                associationIndex = associationIndex.wrapping_add(1);
                            }
                            foundPreviousCell = AVIF_TRUE;
                            break;
                        } else {
                            dedupIndex = dedupIndex.wrapping_add(1);
                        }
                    }
                    if foundPreviousCell != 0 {
                        current_block_335 = 0;
                    } else {
                        current_block_335 = 1;
                    }
                } else {
                    current_block_335 = 1;
                }
            } else {
                current_block_335 = 1;
            }
            match current_block_335 {
                0 => {}
                _ => {
                    let mut itemMetadata: *const avifImage = imageMetadata;
                    if isToneMappedImage != 0 {
                        itemMetadata = altImageMetadata;
                    } else if (*item).itemCategory == AVIF_ITEM_GAIN_MAP {
                        if !(!(*itemMetadata).gainMap.is_null()
                            && !((*(*itemMetadata).gainMap).image).is_null())
                        {
                            return AVIF_RESULT_INTERNAL_ERROR;
                        }
                        itemMetadata = (*(*itemMetadata).gainMap).image;
                    }
                    let mut imageWidth: u32 = (*itemMetadata).width;
                    let mut imageHeight: u32 = (*itemMetadata).height;
                    if isGrid != 0 {
                        imageWidth = (*item).gridWidth;
                        imageHeight = (*item).gridHeight;
                    }
                    avifItemPropertyDedupStart(dedup);
                    let mut ispe: avifBoxMarker = 0;
                    let result__: avifResult = avifRWStreamWriteFullBox(
                        &mut (*dedup).s,
                        c"ispe".as_ptr(),
                        0,
                        0,
                        0,
                        &mut ispe,
                    );
                    if result__ != AVIF_RESULT_OK {
                        return result__;
                    }
                    let result___0: avifResult = avifRWStreamWriteU32(&mut (*dedup).s, imageWidth);
                    if result___0 != AVIF_RESULT_OK {
                        return result___0;
                    }
                    let result___1: avifResult = avifRWStreamWriteU32(&mut (*dedup).s, imageHeight);
                    if result___1 != AVIF_RESULT_OK {
                        return result___1;
                    }
                    let result___2: avifResult = avifRWStreamFinishBox(&mut (*dedup).s, ispe);
                    if result___2 != AVIF_RESULT_OK {
                        return result___2;
                    }
                    let result___3: avifResult =
                        avifItemPropertyDedupFinish(dedup, s, &mut (*item).associations, 0);
                    if result___3 != AVIF_RESULT_OK {
                        return result___3;
                    }
                    let mut hasPixi: avifBool = AVIF_TRUE;
                    if isToneMappedImage != 0
                        && (*(*imageMetadata).gainMap).altDepth == 0
                        && (*(*imageMetadata).gainMap).altPlaneCount == 0
                    {
                        hasPixi = AVIF_FALSE;
                    }
                    let isAlpha: avifBool = avifIsAlpha((*item).itemCategory);
                    let mut depth: u8 = (*itemMetadata).depth as u8;
                    if (*encoder).sampleTransformRecipe
                        == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_8B_8B
                        || (*encoder).sampleTransformRecipe
                            == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_4B
                        || (*encoder).sampleTransformRecipe
                            == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_8B_OVERLAP_4B
                    {
                        if (*item).itemCategory == AVIF_ITEM_SAMPLE_TRANSFORM {
                            if (depth as i32 != 16) {
                                return AVIF_RESULT_INTERNAL_ERROR;
                            }
                        } else if (*encoder).sampleTransformRecipe
                            == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_8B_8B
                        {
                            depth = 8;
                        } else if (*item).itemCategory == AVIF_ITEM_COLOR
                            || (*item).itemCategory == AVIF_ITEM_ALPHA
                        {
                            depth = 12;
                        } else {
                            if !((*item).itemCategory == AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR
                                || (*item).itemCategory == AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA)
                            {
                                return AVIF_RESULT_INTERNAL_ERROR;
                            }
                            depth = 8;
                        }
                    } else if ((*encoder).sampleTransformRecipe != AVIF_SAMPLE_TRANSFORM_NONE) {
                        return AVIF_RESULT_NOT_IMPLEMENTED;
                    }
                    if hasPixi != 0 {
                        avifItemPropertyDedupStart(dedup);
                        let channelCount: u8 = (if isAlpha != 0
                            || (*itemMetadata).yuvFormat == AVIF_PIXEL_FORMAT_YUV400
                        {
                            1
                        } else {
                            3
                        }) as u8;
                        let mut pixi: avifBoxMarker = 0;
                        let flags: u32 = 0;
                        let result___4: avifResult = avifRWStreamWriteFullBox(
                            &mut (*dedup).s,
                            c"pixi".as_ptr(),
                            0,
                            0,
                            flags,
                            &mut pixi,
                        );
                        if result___4 != AVIF_RESULT_OK {
                            return result___4;
                        }
                        let result___5: avifResult =
                            avifRWStreamWriteU8(&mut (*dedup).s, channelCount);
                        if result___5 != AVIF_RESULT_OK {
                            return result___5;
                        }
                        let mut chan: u8 = 0;
                        while (chan as i32) < channelCount as i32 {
                            let result___6: avifResult =
                                avifRWStreamWriteU8(&mut (*dedup).s, depth);
                            if result___6 != AVIF_RESULT_OK {
                                return result___6;
                            }
                            chan = chan.wrapping_add(1);
                        }
                        let result___7: avifResult = avifRWStreamFinishBox(&mut (*dedup).s, pixi);
                        if result___7 != AVIF_RESULT_OK {
                            return result___7;
                        }
                        let result___8: avifResult =
                            avifItemPropertyDedupFinish(dedup, s, &mut (*item).associations, 0);
                        if result___8 != AVIF_RESULT_OK {
                            return result___8;
                        }
                    }
                    if !(*item).codec.is_null() {
                        avifItemPropertyDedupStart(dedup);
                        let result___9: avifResult = writeConfigBox(
                            &mut (*dedup).s,
                            &(*item).av1C,
                            (*(*encoder).data).configPropName,
                        );
                        if result___9 != AVIF_RESULT_OK {
                            return result___9;
                        }
                        let result___10: avifResult =
                            avifItemPropertyDedupFinish(dedup, s, &mut (*item).associations, 1);
                        if result___10 != AVIF_RESULT_OK {
                            return result___10;
                        }
                    }
                    if isAlpha != 0 {
                        avifItemPropertyDedupStart(dedup);
                        let mut auxC: avifBoxMarker = 0;
                        let result___11: avifResult = avifRWStreamWriteFullBox(
                            &mut (*dedup).s,
                            c"auxC".as_ptr(),
                            0,
                            0,
                            0,
                            &mut auxC,
                        );
                        if result___11 != AVIF_RESULT_OK {
                            return result___11;
                        }
                        let result___12: avifResult = avifRWStreamWriteChars(
                            &mut (*dedup).s,
                            core::ptr::addr_of!(alphaURN).cast::<core::ffi::c_char>(),
                            alphaURNSize,
                        );
                        if result___12 != AVIF_RESULT_OK {
                            return result___12;
                        }
                        let result___13: avifResult = avifRWStreamFinishBox(&mut (*dedup).s, auxC);
                        if result___13 != AVIF_RESULT_OK {
                            return result___13;
                        }
                        let result___14: avifResult =
                            avifItemPropertyDedupFinish(dedup, s, &mut (*item).associations, 0);
                        if result___14 != AVIF_RESULT_OK {
                            return result___14;
                        }
                    } else if (*item).itemCategory == AVIF_ITEM_COLOR {
                        let result___15: avifResult = avifEncoderWriteColorProperties(
                            s,
                            itemMetadata,
                            &mut (*item).associations,
                            dedup,
                        );
                        if result___15 != AVIF_RESULT_OK {
                            return result___15;
                        }
                        let result___16: avifResult = avifEncoderWriteHDRProperties(
                            &mut (*dedup).s,
                            s,
                            itemMetadata,
                            &mut (*item).associations,
                            dedup,
                        );
                        if result___16 != AVIF_RESULT_OK {
                            return result___16;
                        }
                    } else if (*item).itemCategory == AVIF_ITEM_GAIN_MAP {
                        let result___17: avifResult = avifEncoderWriteNclxProperty(
                            &mut (*dedup).s,
                            s,
                            itemMetadata,
                            &mut (*item).associations,
                            dedup,
                        );
                        if result___17 != AVIF_RESULT_OK {
                            return result___17;
                        }
                        let result___18: avifResult = avifEncoderWritePaspProperty(
                            &mut (*dedup).s,
                            s,
                            imageMetadata,
                            &mut (*item).associations,
                            dedup,
                        );
                        if result___18 != AVIF_RESULT_OK {
                            return result___18;
                        }
                    }
                    if (*item).extraLayerCount > 0 {
                        avifItemPropertyDedupStart(dedup);
                        let mut a1lx: avifBoxMarker = 0;
                        let result___19: avifResult =
                            avifRWStreamWriteBox(&mut (*dedup).s, c"a1lx".as_ptr(), 0, &mut a1lx);
                        if result___19 != AVIF_RESULT_OK {
                            return result___19;
                        }
                        let mut layerSize: [u32; 3] = [0, 0, 0];
                        let mut largeSize: avifBool = AVIF_FALSE;
                        let mut validLayer: u32 = 0;
                        while validLayer < (*item).extraLayerCount {
                            let size: u32 = (*(*(*item).encodeOutput)
                                .samples
                                .sample
                                .offset(validLayer as isize))
                            .data
                            .size as u32;
                            layerSize[validLayer as usize] = size;
                            if size > 0xffff {
                                largeSize = AVIF_TRUE;
                            }
                            validLayer = validLayer.wrapping_add(1);
                        }
                        let result___20: avifResult = avifRWStreamWriteBits(&mut (*dedup).s, 0, 7);
                        if result___20 != AVIF_RESULT_OK {
                            return result___20;
                        }
                        let result___21: avifResult = avifRWStreamWriteBits(
                            &mut (*dedup).s,
                            (if largeSize != 0 { 1 } else { 0 }) as u32,
                            1,
                        ) as avifResult;
                        if result___21 != AVIF_RESULT_OK {
                            return result___21;
                        }
                        let mut layer: u32 = 0;
                        while layer < (AVIF_MAX_AV1_LAYER_COUNT - 1) as u32 {
                            if largeSize != 0 {
                                let result___22: avifResult = avifRWStreamWriteU32(
                                    &mut (*dedup).s,
                                    layerSize[layer as usize],
                                )
                                    as avifResult;
                                if result___22 != AVIF_RESULT_OK {
                                    return result___22;
                                }
                            } else {
                                let result___23: avifResult = avifRWStreamWriteU16(
                                    &mut (*dedup).s,
                                    layerSize[layer as usize] as u16,
                                )
                                    as avifResult;
                                if result___23 != AVIF_RESULT_OK {
                                    return result___23;
                                }
                            }
                            layer = layer.wrapping_add(1);
                        }
                        let result___24: avifResult = avifRWStreamFinishBox(&mut (*dedup).s, a1lx);
                        if result___24 != AVIF_RESULT_OK {
                            return result___24;
                        }
                        let result___25: avifResult =
                            avifItemPropertyDedupFinish(dedup, s, &mut (*item).associations, 0);
                        if result___25 != AVIF_RESULT_OK {
                            return result___25;
                        }
                    }
                    let mut i: usize = 0;
                    while i < (*itemMetadata).numProperties {
                        avifItemPropertyDedupStart(dedup);
                        let prop: *const avifImageItemProperty = (*itemMetadata).properties.add(i);
                        let mut propMarker: avifBoxMarker = 0;
                        let result___26: avifResult = avifRWStreamWriteBox(
                            &mut (*dedup).s,
                            (*prop).boxtype.as_ptr() as *const core::ffi::c_char,
                            0,
                            &mut propMarker,
                        );
                        if result___26 != AVIF_RESULT_OK {
                            return result___26;
                        }
                        if memcmp(
                            (*prop).boxtype.as_ptr() as *const core::ffi::c_void,
                            c"uuid".as_ptr() as *const core::ffi::c_void,
                            4,
                        ) == 0
                        {
                            let result___27: avifResult = avifRWStreamWrite(
                                &mut (*dedup).s,
                                (*prop).usertype.as_ptr() as *const core::ffi::c_void,
                                16,
                            );
                            if result___27 != AVIF_RESULT_OK {
                                return result___27;
                            }
                        }
                        let result___28: avifResult = avifRWStreamWrite(
                            &mut (*dedup).s,
                            (*prop).boxPayload.data as *const core::ffi::c_void,
                            (*prop).boxPayload.size,
                        );
                        if result___28 != AVIF_RESULT_OK {
                            return result___28;
                        }
                        let result___29: avifResult =
                            avifRWStreamFinishBox(&mut (*dedup).s, propMarker);
                        if result___29 != AVIF_RESULT_OK {
                            return result___29;
                        }
                        let result___30: avifResult =
                            avifItemPropertyDedupFinish(dedup, s, &mut (*item).associations, 0);
                        if result___30 != AVIF_RESULT_OK {
                            return result___30;
                        }
                        i = i.wrapping_add(1);
                    }
                    if (*item).itemCategory == AVIF_ITEM_COLOR {
                        let result___31: avifResult = avifEncoderWriteTransformativeProperties(
                            &mut (*dedup).s,
                            s,
                            itemMetadata,
                            &mut (*item).associations,
                            dedup,
                        );
                        if result___31 != AVIF_RESULT_OK {
                            return result___31;
                        }
                    } else if (*item).itemCategory == AVIF_ITEM_ALPHA {
                        let result___32: avifResult = avifEncoderWriteTransformativeProperties(
                            &mut (*dedup).s,
                            s,
                            itemMetadata,
                            &mut (*item).associations,
                            dedup,
                        );
                        if result___32 != AVIF_RESULT_OK {
                            return result___32;
                        }
                    } else if (*item).itemCategory == AVIF_ITEM_GAIN_MAP {
                        if (*imageMetadata).transformFlags & AVIF_TRANSFORM_CLAP != 0 {
                            if !((*imageMetadata).width != (*itemMetadata).width
                                || (*imageMetadata).height != (*itemMetadata).height)
                            {
                                return AVIF_RESULT_NOT_IMPLEMENTED;
                            }
                        }
                        if ((*itemMetadata).transformFlags != AVIF_TRANSFORM_NONE) {
                            return AVIF_RESULT_ENCODE_GAIN_MAP_FAILED;
                        }
                        let result___33: avifResult = avifEncoderWriteTransformativeProperties(
                            &mut (*dedup).s,
                            s,
                            imageMetadata,
                            &mut (*item).associations,
                            dedup,
                        );
                        if result___33 != AVIF_RESULT_OK {
                            return result___33;
                        }
                    }
                }
            }
        }
        itemIndex = itemIndex.wrapping_add(1);
    }
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifEncoderFinish")]
pub unsafe extern "C" fn avifEncoderFinish(
    encoder: *mut avifEncoder,
    output: *mut avifRWData,
) -> avifResult {
    avifDiagnosticsClearError(&mut (*encoder).diag);
    if (*(*encoder).data).items.count == 0 {
        return AVIF_RESULT_NO_CONTENT;
    }
    let codecType: avifCodecType = avifEncoderGetCodecType(encoder);
    if codecType == AVIF_CODEC_TYPE_UNKNOWN {
        return AVIF_RESULT_NO_CODEC_AVAILABLE;
    }
    let mut itemIndex: u32 = 0;
    while itemIndex < (*(*encoder).data).items.count {
        let item: *mut avifEncoderItem = (*(*encoder).data).items.item.offset(itemIndex as isize);
        if !(*item).codec.is_null() {
            if (*(*item).codec)
                .encodeFinish
                .expect("non-null function pointer")(
                (*item).codec as *mut avifCodec,
                (*item).encodeOutput,
            ) == 0
            {
                return avifGetErrorForItemCategory((*item).itemCategory);
            }
            if (*(*item).encodeOutput).samples.count != (*(*encoder).data).frames.count {
                return avifGetErrorForItemCategory((*item).itemCategory);
            }
            if (*item).extraLayerCount > 0
                && (*(*item).encodeOutput).samples.count != (*item).extraLayerCount.wrapping_add(1)
            {
                avifDiagnosticsPrintf(
                    &mut (*encoder).diag as *mut avifDiagnostics,
                    c"Expected %u frames given to avifEncoderAddImage() to encode this layered image according to extraLayerCount, but got %u frames.".as_ptr(),
                    (*item).extraLayerCount.wrapping_add(1),
                    (*(*item).encodeOutput).samples.count,
                );
                return AVIF_RESULT_INVALID_ARGUMENT;
            }
        }
        itemIndex = itemIndex.wrapping_add(1);
    }
    let mut itemIndex_0: u32 = 0;
    while itemIndex_0 < (*(*encoder).data).items.count {
        let item_0: *mut avifEncoderItem =
            (*(*encoder).data).items.item.offset(itemIndex_0 as isize);
        if (*(*item_0).encodeOutput).samples.count > 0 {
            let firstSample: *const avifEncodeSample =
                &mut *((*(*item_0).encodeOutput).samples.sample) as *mut avifEncodeSample;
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
                &(*firstSample).data as *const avifRWData as *const avifROData,
                codecType,
            ) == 0
            {
                return avifGetErrorForItemCategory((*item_0).itemCategory);
            }
            (*item_0).av1C = sequenceHeader.av1C;
        }
        itemIndex_0 = itemIndex_0.wrapping_add(1);
    }
    let imageMetadata: *const avifImage = (*(*encoder).data).imageMetadata;
    let now: u64 = crate::platform::current_time();
    let mut modificationTime: u64 = if (*encoder).modificationTime != 0 {
        (*encoder).modificationTime
    } else {
        now
    };
    let mut creationTime: u64 = if (*encoder).creationTime != 0 {
        (*encoder).creationTime
    } else {
        modificationTime
    };
    creationTime = creationTime.wrapping_add(2082844800);
    modificationTime = modificationTime.wrapping_add(2082844800);
    let mut s: avifRWStream = avifRWStream {
        raw: core::ptr::null_mut(),
        offset: 0,
        numUsedBitsInPartialByte: 0,
    };
    avifRWStreamStart(&mut s, output);
    let isSequence: avifBool =
        ((*encoder).extraLayerCount == 0 && (*(*encoder).data).frames.count > 1) as i32;
    let mut majorBrand: *const core::ffi::c_char = c"avif".as_ptr();
    if isSequence != 0 {
        majorBrand = c"avis".as_ptr();
    }
    let minorVersion: u32 = 0;
    let mut useAvioBrand: avifBool = 0;
    if isSequence != 0 {
        useAvioBrand = AVIF_FALSE;
        let mut itemIndex_1: u32 = 0;
        while itemIndex_1 < (*(*encoder).data).items.count {
            let item_1: *mut avifEncoderItem =
                (*(*encoder).data).items.item.offset(itemIndex_1 as isize);
            if ((*(*item_1).encodeOutput).samples.count != 0) {
                let mut onlySyncSamples: avifBool = AVIF_TRUE;
                let mut sampleIndex: u32 = 0;
                while sampleIndex < (*(*item_1).encodeOutput).samples.count {
                    if (*(*(*item_1).encodeOutput)
                        .samples
                        .sample
                        .offset(sampleIndex as isize))
                    .sync
                        == 0
                    {
                        onlySyncSamples = AVIF_FALSE;
                        break;
                    } else {
                        sampleIndex = sampleIndex.wrapping_add(1);
                    }
                }
                if onlySyncSamples != 0 {
                    useAvioBrand = AVIF_TRUE;
                    break;
                }
            }
            itemIndex_1 = itemIndex_1.wrapping_add(1);
        }
    } else {
        useAvioBrand = AVIF_FALSE;
    }
    let mut ftyp: avifBoxMarker = 0;
    let result__: avifResult = avifRWStreamWriteBox(&mut s, c"ftyp".as_ptr(), 0, &mut ftyp);
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    let result___0: avifResult = avifRWStreamWriteChars(&mut s, majorBrand, 4);
    if result___0 != AVIF_RESULT_OK {
        return result___0;
    }
    let result___1: avifResult = avifRWStreamWriteU32(&mut s, minorVersion);
    if result___1 != AVIF_RESULT_OK {
        return result___1;
    }
    let result___2: avifResult = avifRWStreamWriteChars(&mut s, c"avif".as_ptr(), 4);
    if result___2 != AVIF_RESULT_OK {
        return result___2;
    }
    if useAvioBrand != 0 {
        let result___3: avifResult = avifRWStreamWriteChars(&mut s, c"avio".as_ptr(), 4);
        if result___3 != AVIF_RESULT_OK {
            return result___3;
        }
    }
    if isSequence != 0 {
        let result___4: avifResult = avifRWStreamWriteChars(&mut s, c"avis".as_ptr(), 4);
        if result___4 != AVIF_RESULT_OK {
            return result___4;
        }
        let result___5: avifResult = avifRWStreamWriteChars(&mut s, c"msf1".as_ptr(), 4);
        if result___5 != AVIF_RESULT_OK {
            return result___5;
        }
        let result___6: avifResult = avifRWStreamWriteChars(&mut s, c"iso8".as_ptr(), 4);
        if result___6 != AVIF_RESULT_OK {
            return result___6;
        }
    }
    let result___7: avifResult = avifRWStreamWriteChars(&mut s, c"mif1".as_ptr(), 4);
    if result___7 != AVIF_RESULT_OK {
        return result___7;
    }
    let result___8: avifResult = avifRWStreamWriteChars(&mut s, c"miaf".as_ptr(), 4);
    if result___8 != AVIF_RESULT_OK {
        return result___8;
    }
    if (*imageMetadata).depth == 8 || (*imageMetadata).depth == 10 {
        if (*imageMetadata).yuvFormat == AVIF_PIXEL_FORMAT_YUV420 {
            let result___9: avifResult = avifRWStreamWriteChars(&mut s, c"MA1B".as_ptr(), 4);
            if result___9 != AVIF_RESULT_OK {
                return result___9;
            }
        } else if (*imageMetadata).yuvFormat == AVIF_PIXEL_FORMAT_YUV444 {
            let result___10: avifResult = avifRWStreamWriteChars(&mut s, c"MA1A".as_ptr(), 4);
            if result___10 != AVIF_RESULT_OK {
                return result___10;
            }
        }
    }
    let mut itemIndex_2: u32 = 0;
    while itemIndex_2 < (*(*encoder).data).items.count {
        if memcmp(
            (*(*(*encoder).data).items.item.offset(itemIndex_2 as isize))
                .type_0
                .as_mut_ptr() as *const core::ffi::c_void,
            c"tmap".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            let result___11: avifResult = avifRWStreamWriteChars(&mut s, c"tmap".as_ptr(), 4);
            if result___11 != AVIF_RESULT_OK {
                return result___11;
            }
            break;
        } else {
            itemIndex_2 = itemIndex_2.wrapping_add(1);
        }
    }
    let result___12: avifResult = avifRWStreamFinishBox(&mut s, ftyp);
    if result___12 != AVIF_RESULT_OK {
        return result___12;
    }
    let mut meta: avifBoxMarker = 0;
    let result___13: avifResult =
        avifRWStreamWriteFullBox(&mut s, c"meta".as_ptr(), 0, 0, 0, &mut meta);
    if result___13 != AVIF_RESULT_OK {
        return result___13;
    }
    let result___14: avifResult = avifRWStreamWriteHandlerBox(&mut s, c"pict".as_ptr());
    if result___14 != AVIF_RESULT_OK {
        return result___14;
    }
    let largeItemIDs: avifBool = ((*(*encoder).data).lastItemID > u16::MAX as u32
        || (*(*encoder).data).items.count > u16::MAX as u32)
        as i32;
    if (*(*encoder).data).primaryItemID != 0 {
        if largeItemIDs != 0 {
            let result___15: avifResult = avifRWStreamWriteFullBox(
                &mut s,
                c"pitm".as_ptr(),
                size_of::<u32>(),
                1,
                0,
                core::ptr::null_mut(),
            );
            if result___15 != AVIF_RESULT_OK {
                return result___15;
            }
            let result___16: avifResult =
                avifRWStreamWriteU32(&mut s, (*(*encoder).data).primaryItemID);
            if result___16 != AVIF_RESULT_OK {
                return result___16;
            }
        } else {
            let result___17: avifResult = avifRWStreamWriteFullBox(
                &mut s,
                c"pitm".as_ptr(),
                size_of::<u16>(),
                0,
                0,
                core::ptr::null_mut(),
            );
            if result___17 != AVIF_RESULT_OK {
                return result___17;
            }
            let result___18: avifResult =
                avifRWStreamWriteU16(&mut s, (*(*encoder).data).primaryItemID as u16) as avifResult;
            if result___18 != AVIF_RESULT_OK {
                return result___18;
            }
        }
    }
    let mut iloc: avifBoxMarker = 0;
    let result___19: avifResult = avifRWStreamWriteFullBox(
        &mut s,
        c"iloc".as_ptr(),
        0,
        if largeItemIDs != 0 { 2 } else { 0 },
        0,
        &mut iloc,
    ) as avifResult;
    if result___19 != AVIF_RESULT_OK {
        return result___19;
    }
    let result___20: avifResult = avifRWStreamWriteBits(&mut s, 4, 4);
    if result___20 != AVIF_RESULT_OK {
        return result___20;
    }
    let result___21: avifResult = avifRWStreamWriteBits(&mut s, 4, 4);
    if result___21 != AVIF_RESULT_OK {
        return result___21;
    }
    let result___22: avifResult = avifRWStreamWriteBits(&mut s, 0, 4);
    if result___22 != AVIF_RESULT_OK {
        return result___22;
    }
    let result___23: avifResult = avifRWStreamWriteBits(&mut s, 0, 4);
    if result___23 != AVIF_RESULT_OK {
        return result___23;
    }
    if largeItemIDs != 0 {
        let result___24: avifResult = avifRWStreamWriteU32(&mut s, (*(*encoder).data).items.count);
        if result___24 != AVIF_RESULT_OK {
            return result___24;
        }
    } else {
        let result___25: avifResult =
            avifRWStreamWriteU16(&mut s, (*(*encoder).data).items.count as u16) as avifResult;
        if result___25 != AVIF_RESULT_OK {
            return result___25;
        }
    }
    let mut itemIndex_3: u32 = 0;
    while itemIndex_3 < (*(*encoder).data).items.count {
        let item_2: *mut avifEncoderItem =
            (*(*encoder).data).items.item.offset(itemIndex_3 as isize);
        if largeItemIDs != 0 {
            let result___26: avifResult = avifRWStreamWriteU32(&mut s, (*item_2).id);
            if result___26 != AVIF_RESULT_OK {
                return result___26;
            }
            let result___27: avifResult = avifRWStreamWriteBits(&mut s, 0, 12);
            if result___27 != AVIF_RESULT_OK {
                return result___27;
            }
            let result___28: avifResult = avifRWStreamWriteBits(&mut s, 0, 4);
            if result___28 != AVIF_RESULT_OK {
                return result___28;
            }
        } else {
            let result___29: avifResult =
                avifRWStreamWriteU16(&mut s, (*item_2).id as u16) as avifResult;
            if result___29 != AVIF_RESULT_OK {
                return result___29;
            }
        }
        let result___30: avifResult = avifRWStreamWriteU16(&mut s, 0);
        if result___30 != AVIF_RESULT_OK {
            return result___30;
        }
        if (*item_2).extraLayerCount > 0 {
            let layerCount: u32 = (*item_2).extraLayerCount.wrapping_add(1);
            let result___31: avifResult =
                avifRWStreamWriteU16(&mut s, layerCount as u16) as avifResult;
            if result___31 != AVIF_RESULT_OK {
                return result___31;
            }
            let mut i: u32 = 0;
            while i < layerCount {
                let result___32: avifResult = avifEncoderItemAddMdatFixup(item_2, &s);
                if result___32 != AVIF_RESULT_OK {
                    return result___32;
                }
                let result___33: avifResult = avifRWStreamWriteU32(&mut s, 0);
                if result___33 != AVIF_RESULT_OK {
                    return result___33;
                }
                let result___34: avifResult = avifRWStreamWriteU32(
                    &mut s,
                    (*(*(*item_2).encodeOutput).samples.sample.offset(i as isize))
                        .data
                        .size as u32,
                ) as avifResult;
                if result___34 != AVIF_RESULT_OK {
                    return result___34;
                }
                i = i.wrapping_add(1);
            }
        } else {
            let mut contentSize: u32 = (*item_2).metadataPayload.size as u32;
            if (*(*item_2).encodeOutput).samples.count > 0 {
                contentSize = (*((*(*item_2).encodeOutput).samples.sample)).data.size as u32;
            }
            let result___35: avifResult = avifRWStreamWriteU16(&mut s, 1);
            if result___35 != AVIF_RESULT_OK {
                return result___35;
            }
            let result___36: avifResult = avifEncoderItemAddMdatFixup(item_2, &s);
            if result___36 != AVIF_RESULT_OK {
                return result___36;
            }
            let result___37: avifResult = avifRWStreamWriteU32(&mut s, 0);
            if result___37 != AVIF_RESULT_OK {
                return result___37;
            }
            let result___38: avifResult = avifRWStreamWriteU32(&mut s, contentSize);
            if result___38 != AVIF_RESULT_OK {
                return result___38;
            }
        }
        itemIndex_3 = itemIndex_3.wrapping_add(1);
    }
    let result___39: avifResult = avifRWStreamFinishBox(&mut s, iloc);
    if result___39 != AVIF_RESULT_OK {
        return result___39;
    }
    let mut iinf: avifBoxMarker = 0;
    let result___40: avifResult = avifRWStreamWriteFullBox(
        &mut s,
        c"iinf".as_ptr(),
        0,
        if largeItemIDs != 0 { 1 } else { 0 },
        0,
        &mut iinf,
    ) as avifResult;
    if result___40 != AVIF_RESULT_OK {
        return result___40;
    }
    if largeItemIDs != 0 {
        let result___41: avifResult = avifRWStreamWriteU32(&mut s, (*(*encoder).data).items.count);
        if result___41 != AVIF_RESULT_OK {
            return result___41;
        }
    } else {
        let result___42: avifResult =
            avifRWStreamWriteU16(&mut s, (*(*encoder).data).items.count as u16) as avifResult;
        if result___42 != AVIF_RESULT_OK {
            return result___42;
        }
    }
    let mut itemIndex_4: u32 = 0;
    while itemIndex_4 < (*(*encoder).data).items.count {
        let item_3: *mut avifEncoderItem =
            (*(*encoder).data).items.item.offset(itemIndex_4 as isize);
        let flags: u32 = (if (*item_3).hiddenImage != 0 { 1 } else { 0 }) as u32;
        let mut infe: avifBoxMarker = 0;
        let result___43: avifResult = avifRWStreamWriteFullBox(
            &mut s,
            c"infe".as_ptr(),
            0,
            if largeItemIDs != 0 { 3 } else { 2 },
            flags,
            &mut infe,
        ) as avifResult;
        if result___43 != AVIF_RESULT_OK {
            return result___43;
        }
        if largeItemIDs != 0 {
            let result___44: avifResult = avifRWStreamWriteU32(&mut s, (*item_3).id);
            if result___44 != AVIF_RESULT_OK {
                return result___44;
            }
        } else {
            let result___45: avifResult =
                avifRWStreamWriteU16(&mut s, (*item_3).id as u16) as avifResult;
            if result___45 != AVIF_RESULT_OK {
                return result___45;
            }
        }
        let result___46: avifResult = avifRWStreamWriteU16(&mut s, 0);
        if result___46 != AVIF_RESULT_OK {
            return result___46;
        }
        let result___47: avifResult = avifRWStreamWrite(
            &mut s,
            (*item_3).type_0.as_mut_ptr() as *const core::ffi::c_void,
            4,
        );
        if result___47 != AVIF_RESULT_OK {
            return result___47;
        }
        let result___48: avifResult =
            avifRWStreamWriteChars(&mut s, (*item_3).infeName, (*item_3).infeNameSize);
        if result___48 != AVIF_RESULT_OK {
            return result___48;
        }
        if memcmp(
            (*item_3).type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"mime".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            let result___49: avifResult = avifRWStreamWriteChars(
                &mut s,
                (*item_3).infeContentType,
                (*item_3).infeContentTypeSize,
            );
            if result___49 != AVIF_RESULT_OK {
                return result___49;
            }
        } else if memcmp(
            (*item_3).type_0.as_mut_ptr() as *const core::ffi::c_void,
            c"uri ".as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
        {
            return AVIF_RESULT_NOT_IMPLEMENTED;
        }
        let result___50: avifResult = avifRWStreamFinishBox(&mut s, infe);
        if result___50 != AVIF_RESULT_OK {
            return result___50;
        }
        itemIndex_4 = itemIndex_4.wrapping_add(1);
    }
    let result___51: avifResult = avifRWStreamFinishBox(&mut s, iinf);
    if result___51 != AVIF_RESULT_OK {
        return result___51;
    }
    let mut iref: avifBoxMarker = 0;
    let mut itemIndex_5: u32 = 0;
    while itemIndex_5 < (*(*encoder).data).items.count {
        let item_4: *mut avifEncoderItem =
            (*(*encoder).data).items.item.offset(itemIndex_5 as isize);
        let mut dimgCount: u16 = 0;
        let mut dimgIndex: u32 = 0;
        while dimgIndex < (*(*encoder).data).items.count {
            let dimgItem: *mut avifEncoderItem =
                (*(*encoder).data).items.item.offset(dimgIndex as isize);
            if (*dimgItem).dimgFromID == (*item_4).id {
                dimgCount = dimgCount.wrapping_add(1);
            }
            dimgIndex = dimgIndex.wrapping_add(1);
        }
        if dimgCount as i32 > 0 {
            if iref == 0 {
                let result___52: avifResult = avifRWStreamWriteFullBox(
                    &mut s,
                    c"iref".as_ptr(),
                    0,
                    if largeItemIDs != 0 { 1 } else { 0 },
                    0,
                    &mut iref,
                ) as avifResult;
                if result___52 != AVIF_RESULT_OK {
                    return result___52;
                }
            }
            let mut refType: avifBoxMarker = 0;
            let result___53: avifResult =
                avifRWStreamWriteBox(&mut s, c"dimg".as_ptr(), 0, &mut refType);
            if result___53 != AVIF_RESULT_OK {
                return result___53;
            }
            if largeItemIDs != 0 {
                let result___54: avifResult = avifRWStreamWriteU32(&mut s, (*item_4).id);
                if result___54 != AVIF_RESULT_OK {
                    return result___54;
                }
            } else {
                let result___55: avifResult =
                    avifRWStreamWriteU16(&mut s, (*item_4).id as u16) as avifResult;
                if result___55 != AVIF_RESULT_OK {
                    return result___55;
                }
            }
            let result___56: avifResult = avifRWStreamWriteU16(&mut s, dimgCount);
            if result___56 != AVIF_RESULT_OK {
                return result___56;
            }
            let mut dimgIndex_0: u32 = 0;
            while dimgIndex_0 < (*(*encoder).data).items.count {
                let dimgItem_0: *mut avifEncoderItem =
                    (*(*encoder).data).items.item.offset(dimgIndex_0 as isize);
                if (*dimgItem_0).dimgFromID == (*item_4).id {
                    if largeItemIDs != 0 {
                        let result___57: avifResult =
                            avifRWStreamWriteU32(&mut s, (*dimgItem_0).id);
                        if result___57 != AVIF_RESULT_OK {
                            return result___57;
                        }
                    } else {
                        let result___58: avifResult =
                            avifRWStreamWriteU16(&mut s, (*dimgItem_0).id as u16) as avifResult;
                        if result___58 != AVIF_RESULT_OK {
                            return result___58;
                        }
                    }
                }
                dimgIndex_0 = dimgIndex_0.wrapping_add(1);
            }
            let result___59: avifResult = avifRWStreamFinishBox(&mut s, refType);
            if result___59 != AVIF_RESULT_OK {
                return result___59;
            }
        }
        if (*item_4).irefToID != 0 {
            if iref == 0 {
                let result___60: avifResult = avifRWStreamWriteFullBox(
                    &mut s,
                    c"iref".as_ptr(),
                    0,
                    if largeItemIDs != 0 { 1 } else { 0 },
                    0,
                    &mut iref,
                ) as avifResult;
                if result___60 != AVIF_RESULT_OK {
                    return result___60;
                }
            }
            let mut refType_0: avifBoxMarker = 0;
            let result___61: avifResult =
                avifRWStreamWriteBox(&mut s, (*item_4).irefType, 0, &mut refType_0);
            if result___61 != AVIF_RESULT_OK {
                return result___61;
            }
            if largeItemIDs != 0 {
                let result___62: avifResult = avifRWStreamWriteU32(&mut s, (*item_4).id);
                if result___62 != AVIF_RESULT_OK {
                    return result___62;
                }
                let result___63: avifResult = avifRWStreamWriteU16(&mut s, 1);
                if result___63 != AVIF_RESULT_OK {
                    return result___63;
                }
                let result___64: avifResult = avifRWStreamWriteU32(&mut s, (*item_4).irefToID);
                if result___64 != AVIF_RESULT_OK {
                    return result___64;
                }
            } else {
                let result___65: avifResult =
                    avifRWStreamWriteU16(&mut s, (*item_4).id as u16) as avifResult;
                if result___65 != AVIF_RESULT_OK {
                    return result___65;
                }
                let result___66: avifResult = avifRWStreamWriteU16(&mut s, 1);
                if result___66 != AVIF_RESULT_OK {
                    return result___66;
                }
                let result___67: avifResult =
                    avifRWStreamWriteU16(&mut s, (*item_4).irefToID as u16) as avifResult;
                if result___67 != AVIF_RESULT_OK {
                    return result___67;
                }
            }
            let result___68: avifResult = avifRWStreamFinishBox(&mut s, refType_0);
            if result___68 != AVIF_RESULT_OK {
                return result___68;
            }
        }
        itemIndex_5 = itemIndex_5.wrapping_add(1);
    }
    if iref != 0 {
        let result___69: avifResult = avifRWStreamFinishBox(&mut s, iref);
        if result___69 != AVIF_RESULT_OK {
            return result___69;
        }
    }
    let mut iprp: avifBoxMarker = 0;
    let result___70: avifResult = avifRWStreamWriteBox(&mut s, c"iprp".as_ptr(), 0, &mut iprp);
    if result___70 != AVIF_RESULT_OK {
        return result___70;
    }
    let mut dedup: *mut avifItemPropertyDedup = avifItemPropertyDedupCreate();
    if dedup.is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    let mut ipco: avifBoxMarker = 0;
    let result___71: avifResult = avifRWStreamWriteBox(&mut s, c"ipco".as_ptr(), 0, &mut ipco);
    if result___71 != AVIF_RESULT_OK {
        return result___71;
    }
    let mut altImageMetadata: *mut avifImage = core::ptr::null_mut();
    altImageMetadata = (*(*encoder).data).altImageMetadata;
    let mut result: avifResult =
        avifRWStreamWriteProperties(dedup, &mut s, encoder, imageMetadata, altImageMetadata);
    avifItemPropertyDedupDestroy(dedup);
    dedup = core::ptr::null_mut();
    let result___72: avifResult = result;
    if result___72 != AVIF_RESULT_OK {
        return result___72;
    }
    let result___73: avifResult = avifRWStreamFinishBox(&mut s, ipco);
    if result___73 != AVIF_RESULT_OK {
        return result___73;
    }
    let mut ipma: avifBoxMarker = 0;
    let result___74: avifResult = avifRWStreamWriteFullBox(
        &mut s,
        c"ipma".as_ptr(),
        0,
        if largeItemIDs != 0 { 1 } else { 0 },
        0,
        &mut ipma,
    ) as avifResult;
    if result___74 != AVIF_RESULT_OK {
        return result___74;
    }
    let mut ipmaCount: u32 = 0;
    let mut itemIndex_6: u32 = 0;
    while itemIndex_6 < (*(*encoder).data).items.count {
        let item_5: *mut avifEncoderItem =
            (*(*encoder).data).items.item.offset(itemIndex_6 as isize);
        if (*item_5).associations.count > 0 {
            if (ipmaCount >= 4294967295) {
                return AVIF_RESULT_INVALID_ARGUMENT;
            }
            ipmaCount = ipmaCount.wrapping_add(1);
        }
        itemIndex_6 = itemIndex_6.wrapping_add(1);
    }
    let result___75: avifResult = avifRWStreamWriteU32(&mut s, ipmaCount);
    if result___75 != AVIF_RESULT_OK {
        return result___75;
    }
    let mut itemIndex_7: u32 = 0;
    while itemIndex_7 < (*(*encoder).data).items.count {
        let item_6: *mut avifEncoderItem =
            (*(*encoder).data).items.item.offset(itemIndex_7 as isize);
        if ((*item_6).associations.count != 0) {
            if largeItemIDs != 0 {
                let result___76: avifResult = avifRWStreamWriteU32(&mut s, (*item_6).id);
                if result___76 != AVIF_RESULT_OK {
                    return result___76;
                }
            } else {
                let result___77: avifResult =
                    avifRWStreamWriteU16(&mut s, (*item_6).id as u16) as avifResult;
                if result___77 != AVIF_RESULT_OK {
                    return result___77;
                }
            }
            if ((*item_6).associations.count >= ((1) << 8) as u32) {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            let result___78: avifResult =
                avifRWStreamWriteU8(&mut s, (*item_6).associations.count as u8) as avifResult;
            if result___78 != AVIF_RESULT_OK {
                return result___78;
            }
            let mut i_0: u32 = 0;
            while i_0 < (*item_6).associations.count {
                let association: *const avifItemPropertyAssociation =
                    (*item_6).associations.association.offset(i_0 as isize);
                let result___79: avifResult = avifRWStreamWriteBits(
                    &mut s,
                    (if (*association).essential != 0 { 1 } else { 0 }) as u32,
                    1,
                ) as avifResult;
                if result___79 != AVIF_RESULT_OK {
                    return result___79;
                }
                if ((*association).property_index as i32 > ((1) << 7) - 1) {
                    return AVIF_RESULT_INTERNAL_ERROR;
                }
                let result___80: avifResult =
                    avifRWStreamWriteBits(&mut s, (*association).property_index as u32, 7)
                        as avifResult;
                if result___80 != AVIF_RESULT_OK {
                    return result___80;
                }
                i_0 = i_0.wrapping_add(1);
            }
        }
        itemIndex_7 = itemIndex_7.wrapping_add(1);
    }
    let result___81: avifResult = avifRWStreamFinishBox(&mut s, ipma);
    if result___81 != AVIF_RESULT_OK {
        return result___81;
    }
    let result___82: avifResult = avifRWStreamFinishBox(&mut s, iprp);
    if result___82 != AVIF_RESULT_OK {
        return result___82;
    }
    if (*(*encoder).data).alternativeItemIDs.count != 0 {
        if ((*(*encoder).data).lastItemID >= 4294967295) {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        (*(*encoder).data).lastItemID = (*(*encoder).data).lastItemID.wrapping_add(1);
        let groupID: u32 = (*(*encoder).data).lastItemID;
        let result___83: avifResult =
            avifWriteAltrGroup(&mut s, groupID, &(*(*encoder).data).alternativeItemIDs);
        if result___83 != AVIF_RESULT_OK {
            return result___83;
        }
    }
    let result___84: avifResult = avifRWStreamFinishBox(&mut s, meta);
    if result___84 != AVIF_RESULT_OK {
        return result___84;
    }
    if isSequence != 0 {
        static mut unityMatrix: [[u8; 4]; 9] = [
            [0, 0x1, 0, 0],
            [0, 0, 0, 0],
            [0, 0, 0, 0],
            [0, 0, 0, 0],
            [0, 0x1, 0, 0],
            [0, 0, 0, 0],
            [0, 0, 0, 0],
            [0, 0, 0, 0],
            [0x40, 0, 0, 0],
        ];
        if (*encoder).repetitionCount < 0
            && (*encoder).repetitionCount != AVIF_REPETITION_COUNT_INFINITE
        {
            return AVIF_RESULT_INVALID_ARGUMENT;
        }
        let mut framesDurationInTimescales: u64 = 0;
        let mut frameIndex: u32 = 0;
        while frameIndex < (*(*encoder).data).frames.count {
            let frame: *const avifEncoderFrame =
                (*(*encoder).data).frames.frame.offset(frameIndex as isize);
            framesDurationInTimescales =
                framesDurationInTimescales.wrapping_add((*frame).durationInTimescales);
            frameIndex = frameIndex.wrapping_add(1);
        }
        let mut durationInTimescales: u64 = 0;
        if (*encoder).repetitionCount == AVIF_REPETITION_COUNT_INFINITE {
            durationInTimescales = AVIF_INDEFINITE_DURATION64;
        } else {
            let loopCount: u64 = ((*encoder).repetitionCount + 1) as u64;
            if (framesDurationInTimescales == 0) {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            if loopCount > u64::MAX.wrapping_div(framesDurationInTimescales) {
                return AVIF_RESULT_INVALID_ARGUMENT;
            }
            durationInTimescales = framesDurationInTimescales.wrapping_mul(loopCount);
        }
        let mut moov: avifBoxMarker = 0;
        let result___85: avifResult = avifRWStreamWriteBox(&mut s, c"moov".as_ptr(), 0, &mut moov);
        if result___85 != AVIF_RESULT_OK {
            return result___85;
        }
        let mut mvhd: avifBoxMarker = 0;
        let result___86: avifResult =
            avifRWStreamWriteFullBox(&mut s, c"mvhd".as_ptr(), 0, 1, 0, &mut mvhd);
        if result___86 != AVIF_RESULT_OK {
            return result___86;
        }
        let result___87: avifResult = avifRWStreamWriteU64(&mut s, creationTime);
        if result___87 != AVIF_RESULT_OK {
            return result___87;
        }
        let result___88: avifResult = avifRWStreamWriteU64(&mut s, modificationTime);
        if result___88 != AVIF_RESULT_OK {
            return result___88;
        }
        let result___89: avifResult =
            avifRWStreamWriteU32(&mut s, (*encoder).timescale as u32) as avifResult;
        if result___89 != AVIF_RESULT_OK {
            return result___89;
        }
        let result___90: avifResult = avifRWStreamWriteU64(&mut s, durationInTimescales);
        if result___90 != AVIF_RESULT_OK {
            return result___90;
        }
        let result___91: avifResult = avifRWStreamWriteU32(&mut s, 0x10000);
        if result___91 != AVIF_RESULT_OK {
            return result___91;
        }
        let result___92: avifResult = avifRWStreamWriteU16(&mut s, 0x100);
        if result___92 != AVIF_RESULT_OK {
            return result___92;
        }
        let result___93: avifResult = avifRWStreamWriteU16(&mut s, 0);
        if result___93 != AVIF_RESULT_OK {
            return result___93;
        }
        let result___94: avifResult = avifRWStreamWriteZeros(&mut s, 8);
        if result___94 != AVIF_RESULT_OK {
            return result___94;
        }
        let result___95: avifResult = avifRWStreamWrite(
            &mut s,
            core::ptr::addr_of!(unityMatrix).cast::<[u8; 4]>() as *const core::ffi::c_void,
            size_of::<[[u8; 4]; 9]>(),
        );
        if result___95 != AVIF_RESULT_OK {
            return result___95;
        }
        let result___96: avifResult = avifRWStreamWriteZeros(&mut s, 24);
        if result___96 != AVIF_RESULT_OK {
            return result___96;
        }
        let result___97: avifResult = avifRWStreamWriteU32(&mut s, (*(*encoder).data).items.count);
        if result___97 != AVIF_RESULT_OK {
            return result___97;
        }
        let result___98: avifResult = avifRWStreamFinishBox(&mut s, mvhd);
        if result___98 != AVIF_RESULT_OK {
            return result___98;
        }
        let mut itemIndex_8: u32 = 0;
        while itemIndex_8 < (*(*encoder).data).items.count {
            let item_7: *mut avifEncoderItem =
                (*(*encoder).data).items.item.offset(itemIndex_8 as isize);
            if ((*(*item_7).encodeOutput).samples.count != 0) {
                let mut syncSamplesCount: u32 = 0;
                let mut sampleIndex_0: u32 = 0;
                while sampleIndex_0 < (*(*item_7).encodeOutput).samples.count {
                    let sample: *mut avifEncodeSample = (*(*item_7).encodeOutput)
                        .samples
                        .sample
                        .offset(sampleIndex_0 as isize);
                    if (*sample).sync != 0 {
                        syncSamplesCount = syncSamplesCount.wrapping_add(1);
                    }
                    sampleIndex_0 = sampleIndex_0.wrapping_add(1);
                }
                let mut trak: avifBoxMarker = 0;
                let result___99: avifResult =
                    avifRWStreamWriteBox(&mut s, c"trak".as_ptr(), 0, &mut trak);
                if result___99 != AVIF_RESULT_OK {
                    return result___99;
                }
                let mut tkhd: avifBoxMarker = 0;
                let result___100: avifResult =
                    avifRWStreamWriteFullBox(&mut s, c"tkhd".as_ptr(), 0, 1, 1, &mut tkhd);
                if result___100 != AVIF_RESULT_OK {
                    return result___100;
                }
                let result___101: avifResult = avifRWStreamWriteU64(&mut s, creationTime);
                if result___101 != AVIF_RESULT_OK {
                    return result___101;
                }
                let result___102: avifResult = avifRWStreamWriteU64(&mut s, modificationTime);
                if result___102 != AVIF_RESULT_OK {
                    return result___102;
                }
                let result___103: avifResult =
                    avifRWStreamWriteU32(&mut s, itemIndex_8.wrapping_add(1));
                if result___103 != AVIF_RESULT_OK {
                    return result___103;
                }
                let result___104: avifResult = avifRWStreamWriteU32(&mut s, 0);
                if result___104 != AVIF_RESULT_OK {
                    return result___104;
                }
                let result___105: avifResult = avifRWStreamWriteU64(&mut s, durationInTimescales);
                if result___105 != AVIF_RESULT_OK {
                    return result___105;
                }
                let result___106: avifResult =
                    avifRWStreamWriteZeros(&mut s, (size_of::<u32>()).wrapping_mul(2));
                if result___106 != AVIF_RESULT_OK {
                    return result___106;
                }
                let result___107: avifResult = avifRWStreamWriteU16(&mut s, 0);
                if result___107 != AVIF_RESULT_OK {
                    return result___107;
                }
                let result___108: avifResult = avifRWStreamWriteU16(&mut s, 0);
                if result___108 != AVIF_RESULT_OK {
                    return result___108;
                }
                let result___109: avifResult = avifRWStreamWriteU16(&mut s, 0);
                if result___109 != AVIF_RESULT_OK {
                    return result___109;
                }
                let result___110: avifResult = avifRWStreamWriteU16(&mut s, 0);
                if result___110 != AVIF_RESULT_OK {
                    return result___110;
                }
                let result___111: avifResult = avifRWStreamWrite(
                    &mut s,
                    core::ptr::addr_of!(unityMatrix).cast::<[u8; 4]>() as *const core::ffi::c_void,
                    size_of::<[[u8; 4]; 9]>(),
                );
                if result___111 != AVIF_RESULT_OK {
                    return result___111;
                }
                let result___112: avifResult =
                    avifRWStreamWriteU32(&mut s, (*imageMetadata).width << 16);
                if result___112 != AVIF_RESULT_OK {
                    return result___112;
                }
                let result___113: avifResult =
                    avifRWStreamWriteU32(&mut s, (*imageMetadata).height << 16);
                if result___113 != AVIF_RESULT_OK {
                    return result___113;
                }
                let result___114: avifResult = avifRWStreamFinishBox(&mut s, tkhd);
                if result___114 != AVIF_RESULT_OK {
                    return result___114;
                }
                if (*item_7).irefToID != 0 {
                    let mut tref: avifBoxMarker = 0;
                    let result___115: avifResult =
                        avifRWStreamWriteBox(&mut s, c"tref".as_ptr(), 0, &mut tref);
                    if result___115 != AVIF_RESULT_OK {
                        return result___115;
                    }
                    let mut refType_1: avifBoxMarker = 0;
                    let result___116: avifResult =
                        avifRWStreamWriteBox(&mut s, (*item_7).irefType, 0, &mut refType_1);
                    if result___116 != AVIF_RESULT_OK {
                        return result___116;
                    }
                    let result___117: avifResult = avifRWStreamWriteU32(&mut s, (*item_7).irefToID);
                    if result___117 != AVIF_RESULT_OK {
                        return result___117;
                    }
                    let result___118: avifResult = avifRWStreamFinishBox(&mut s, refType_1);
                    if result___118 != AVIF_RESULT_OK {
                        return result___118;
                    }
                    let result___119: avifResult = avifRWStreamFinishBox(&mut s, tref);
                    if result___119 != AVIF_RESULT_OK {
                        return result___119;
                    }
                }
                let mut edts: avifBoxMarker = 0;
                let result___120: avifResult =
                    avifRWStreamWriteBox(&mut s, c"edts".as_ptr(), 0, &mut edts);
                if result___120 != AVIF_RESULT_OK {
                    return result___120;
                }
                let elstFlags: u32 = ((*encoder).repetitionCount != 0) as i32 as u32;
                let mut elst: avifBoxMarker = 0;
                let result___121: avifResult =
                    avifRWStreamWriteFullBox(&mut s, c"elst".as_ptr(), 0, 1, elstFlags, &mut elst);
                if result___121 != AVIF_RESULT_OK {
                    return result___121;
                }
                let result___122: avifResult = avifRWStreamWriteU32(&mut s, 1);
                if result___122 != AVIF_RESULT_OK {
                    return result___122;
                }
                let result___123: avifResult =
                    avifRWStreamWriteU64(&mut s, framesDurationInTimescales);
                if result___123 != AVIF_RESULT_OK {
                    return result___123;
                }
                let result___124: avifResult = avifRWStreamWriteU64(&mut s, 0);
                if result___124 != AVIF_RESULT_OK {
                    return result___124;
                }
                let result___125: avifResult = avifRWStreamWriteU16(&mut s, 1);
                if result___125 != AVIF_RESULT_OK {
                    return result___125;
                }
                let result___126: avifResult = avifRWStreamWriteU16(&mut s, 0);
                if result___126 != AVIF_RESULT_OK {
                    return result___126;
                }
                let result___127: avifResult = avifRWStreamFinishBox(&mut s, elst);
                if result___127 != AVIF_RESULT_OK {
                    return result___127;
                }
                let result___128: avifResult = avifRWStreamFinishBox(&mut s, edts);
                if result___128 != AVIF_RESULT_OK {
                    return result___128;
                }
                if (*item_7).itemCategory != AVIF_ITEM_ALPHA {
                    let result___129: avifResult = avifEncoderWriteTrackMetaBox(encoder, &mut s);
                    if result___129 != AVIF_RESULT_OK {
                        return result___129;
                    }
                }
                let mut mdia: avifBoxMarker = 0;
                let result___130: avifResult =
                    avifRWStreamWriteBox(&mut s, c"mdia".as_ptr(), 0, &mut mdia);
                if result___130 != AVIF_RESULT_OK {
                    return result___130;
                }
                let mut mdhd: avifBoxMarker = 0;
                let result___131: avifResult =
                    avifRWStreamWriteFullBox(&mut s, c"mdhd".as_ptr(), 0, 1, 0, &mut mdhd);
                if result___131 != AVIF_RESULT_OK {
                    return result___131;
                }
                let result___132: avifResult = avifRWStreamWriteU64(&mut s, creationTime);
                if result___132 != AVIF_RESULT_OK {
                    return result___132;
                }
                let result___133: avifResult = avifRWStreamWriteU64(&mut s, modificationTime);
                if result___133 != AVIF_RESULT_OK {
                    return result___133;
                }
                let result___134: avifResult =
                    avifRWStreamWriteU32(&mut s, (*encoder).timescale as u32) as avifResult;
                if result___134 != AVIF_RESULT_OK {
                    return result___134;
                }
                let result___135: avifResult =
                    avifRWStreamWriteU64(&mut s, framesDurationInTimescales);
                if result___135 != AVIF_RESULT_OK {
                    return result___135;
                }
                let result___136: avifResult = avifRWStreamWriteU16(&mut s, 21956);
                if result___136 != AVIF_RESULT_OK {
                    return result___136;
                }
                let result___137: avifResult = avifRWStreamWriteU16(&mut s, 0);
                if result___137 != AVIF_RESULT_OK {
                    return result___137;
                }
                let result___138: avifResult = avifRWStreamFinishBox(&mut s, mdhd);
                if result___138 != AVIF_RESULT_OK {
                    return result___138;
                }
                let result___139: avifResult = avifRWStreamWriteHandlerBox(
                    &mut s,
                    if (*item_7).itemCategory == AVIF_ITEM_ALPHA {
                        c"auxv".as_ptr()
                    } else {
                        c"pict".as_ptr()
                    },
                ) as avifResult;
                if result___139 != AVIF_RESULT_OK {
                    return result___139;
                }
                let mut minf: avifBoxMarker = 0;
                let result___140: avifResult =
                    avifRWStreamWriteBox(&mut s, c"minf".as_ptr(), 0, &mut minf);
                if result___140 != AVIF_RESULT_OK {
                    return result___140;
                }
                let mut vmhd: avifBoxMarker = 0;
                let result___141: avifResult =
                    avifRWStreamWriteFullBox(&mut s, c"vmhd".as_ptr(), 0, 0, 1, &mut vmhd);
                if result___141 != AVIF_RESULT_OK {
                    return result___141;
                }
                let result___142: avifResult = avifRWStreamWriteU16(&mut s, 0);
                if result___142 != AVIF_RESULT_OK {
                    return result___142;
                }
                let result___143: avifResult = avifRWStreamWriteZeros(&mut s, 6);
                if result___143 != AVIF_RESULT_OK {
                    return result___143;
                }
                let result___144: avifResult = avifRWStreamFinishBox(&mut s, vmhd);
                if result___144 != AVIF_RESULT_OK {
                    return result___144;
                }
                let mut dinf: avifBoxMarker = 0;
                let result___145: avifResult =
                    avifRWStreamWriteBox(&mut s, c"dinf".as_ptr(), 0, &mut dinf);
                if result___145 != AVIF_RESULT_OK {
                    return result___145;
                }
                let mut dref: avifBoxMarker = 0;
                let result___146: avifResult =
                    avifRWStreamWriteFullBox(&mut s, c"dref".as_ptr(), 0, 0, 0, &mut dref);
                if result___146 != AVIF_RESULT_OK {
                    return result___146;
                }
                let result___147: avifResult = avifRWStreamWriteU32(&mut s, 1);
                if result___147 != AVIF_RESULT_OK {
                    return result___147;
                }
                let result___148: avifResult = avifRWStreamWriteFullBox(
                    &mut s,
                    c"url ".as_ptr(),
                    0,
                    0,
                    1,
                    core::ptr::null_mut(),
                );
                if result___148 != AVIF_RESULT_OK {
                    return result___148;
                }
                let result___149: avifResult = avifRWStreamFinishBox(&mut s, dref);
                if result___149 != AVIF_RESULT_OK {
                    return result___149;
                }
                let result___150: avifResult = avifRWStreamFinishBox(&mut s, dinf);
                if result___150 != AVIF_RESULT_OK {
                    return result___150;
                }
                let mut stbl: avifBoxMarker = 0;
                let result___151: avifResult =
                    avifRWStreamWriteBox(&mut s, c"stbl".as_ptr(), 0, &mut stbl);
                if result___151 != AVIF_RESULT_OK {
                    return result___151;
                }
                let mut stsd: avifBoxMarker = 0;
                let result___152: avifResult =
                    avifRWStreamWriteFullBox(&mut s, c"stsd".as_ptr(), 0, 0, 0, &mut stsd);
                if result___152 != AVIF_RESULT_OK {
                    return result___152;
                }
                let result___153: avifResult = avifRWStreamWriteU32(&mut s, 1);
                if result___153 != AVIF_RESULT_OK {
                    return result___153;
                }
                let mut imageItem: avifBoxMarker = 0;
                let result___154: avifResult = avifRWStreamWriteBox(
                    &mut s,
                    (*(*encoder).data).imageItemType,
                    0,
                    &mut imageItem,
                );
                if result___154 != AVIF_RESULT_OK {
                    return result___154;
                }
                let result___155: avifResult = avifRWStreamWriteZeros(&mut s, 6);
                if result___155 != AVIF_RESULT_OK {
                    return result___155;
                }
                let result___156: avifResult = avifRWStreamWriteU16(&mut s, 1);
                if result___156 != AVIF_RESULT_OK {
                    return result___156;
                }
                let result___157: avifResult = avifRWStreamWriteU16(&mut s, 0);
                if result___157 != AVIF_RESULT_OK {
                    return result___157;
                }
                let result___158: avifResult = avifRWStreamWriteU16(&mut s, 0);
                if result___158 != AVIF_RESULT_OK {
                    return result___158;
                }
                let result___159: avifResult =
                    avifRWStreamWriteZeros(&mut s, (size_of::<u32>()).wrapping_mul(3));
                if result___159 != AVIF_RESULT_OK {
                    return result___159;
                }
                let result___160: avifResult =
                    avifRWStreamWriteU16(&mut s, (*imageMetadata).width as u16) as avifResult;
                if result___160 != AVIF_RESULT_OK {
                    return result___160;
                }
                let result___161: avifResult =
                    avifRWStreamWriteU16(&mut s, (*imageMetadata).height as u16) as avifResult;
                if result___161 != AVIF_RESULT_OK {
                    return result___161;
                }
                let result___162: avifResult = avifRWStreamWriteU32(&mut s, 0x480000);
                if result___162 != AVIF_RESULT_OK {
                    return result___162;
                }
                let result___163: avifResult = avifRWStreamWriteU32(&mut s, 0x480000);
                if result___163 != AVIF_RESULT_OK {
                    return result___163;
                }
                let result___164: avifResult = avifRWStreamWriteU32(&mut s, 0);
                if result___164 != AVIF_RESULT_OK {
                    return result___164;
                }
                let result___165: avifResult = avifRWStreamWriteU16(&mut s, 1);
                if result___165 != AVIF_RESULT_OK {
                    return result___165;
                }
                let result___166: avifResult =
                    avifRWStreamWriteChars(&mut s, c"\nAOM Coding".as_ptr(), 11);
                if result___166 != AVIF_RESULT_OK {
                    return result___166;
                }
                let result___167: avifResult = avifRWStreamWriteZeros(&mut s, (32 - 11));
                if result___167 != AVIF_RESULT_OK {
                    return result___167;
                }
                let result___168: avifResult = avifRWStreamWriteU16(&mut s, 0x18);
                if result___168 != AVIF_RESULT_OK {
                    return result___168;
                }
                let result___169: avifResult = avifRWStreamWriteU16(&mut s, 0xffff);
                if result___169 != AVIF_RESULT_OK {
                    return result___169;
                }
                let result___170: avifResult =
                    writeConfigBox(&mut s, &(*item_7).av1C, (*(*encoder).data).configPropName);
                if result___170 != AVIF_RESULT_OK {
                    return result___170;
                }
                if (*item_7).itemCategory == AVIF_ITEM_COLOR {
                    let result___171: avifResult = avifEncoderWriteColorProperties(
                        &mut s,
                        imageMetadata,
                        core::ptr::null_mut(),
                        core::ptr::null_mut(),
                    );
                    if result___171 != AVIF_RESULT_OK {
                        return result___171;
                    }
                    let result___172: avifResult = avifEncoderWriteHDRProperties(
                        core::ptr::null_mut(),
                        &mut s,
                        imageMetadata,
                        core::ptr::null_mut(),
                        core::ptr::null_mut(),
                    );
                    if result___172 != AVIF_RESULT_OK {
                        return result___172;
                    }
                    let result___173: avifResult = avifEncoderWriteTransformativeProperties(
                        core::ptr::null_mut(),
                        &mut s,
                        imageMetadata,
                        core::ptr::null_mut(),
                        core::ptr::null_mut(),
                    );
                    if result___173 != AVIF_RESULT_OK {
                        return result___173;
                    }
                }
                let mut ccst: avifBoxMarker = 0;
                let result___174: avifResult =
                    avifRWStreamWriteFullBox(&mut s, c"ccst".as_ptr(), 0, 0, 0, &mut ccst);
                if result___174 != AVIF_RESULT_OK {
                    return result___174;
                }
                let result___175: avifResult = avifRWStreamWriteBits(&mut s, 0, 1);
                if result___175 != AVIF_RESULT_OK {
                    return result___175;
                }
                let result___176: avifResult = avifRWStreamWriteBits(&mut s, 1, 1);
                if result___176 != AVIF_RESULT_OK {
                    return result___176;
                }
                let result___177: avifResult = avifRWStreamWriteBits(&mut s, 15, 4);
                if result___177 != AVIF_RESULT_OK {
                    return result___177;
                }
                let result___178: avifResult = avifRWStreamWriteBits(&mut s, 0, 26);
                if result___178 != AVIF_RESULT_OK {
                    return result___178;
                }
                let result___179: avifResult = avifRWStreamFinishBox(&mut s, ccst);
                if result___179 != AVIF_RESULT_OK {
                    return result___179;
                }
                if (*item_7).itemCategory == AVIF_ITEM_ALPHA {
                    let mut auxi: avifBoxMarker = 0;
                    let result___180: avifResult =
                        avifRWStreamWriteFullBox(&mut s, c"auxi".as_ptr(), 0, 0, 0, &mut auxi);
                    if result___180 != AVIF_RESULT_OK {
                        return result___180;
                    }
                    let result___181: avifResult = avifRWStreamWriteChars(
                        &mut s,
                        core::ptr::addr_of!(alphaURN).cast::<core::ffi::c_char>(),
                        alphaURNSize,
                    );
                    if result___181 != AVIF_RESULT_OK {
                        return result___181;
                    }
                    let result___182: avifResult = avifRWStreamFinishBox(&mut s, auxi);
                    if result___182 != AVIF_RESULT_OK {
                        return result___182;
                    }
                }
                let result___183: avifResult = avifRWStreamFinishBox(&mut s, imageItem);
                if result___183 != AVIF_RESULT_OK {
                    return result___183;
                }
                let result___184: avifResult = avifRWStreamFinishBox(&mut s, stsd);
                if result___184 != AVIF_RESULT_OK {
                    return result___184;
                }
                let mut stts: avifBoxMarker = 0;
                let result___185: avifResult =
                    avifRWStreamWriteFullBox(&mut s, c"stts".as_ptr(), 0, 0, 0, &mut stts);
                if result___185 != AVIF_RESULT_OK {
                    return result___185;
                }
                let sttsEntryCountOffset: usize = avifRWStreamOffset(&s);
                let mut sttsEntryCount: u32 = 0;
                let result___186: avifResult = avifRWStreamWriteU32(&mut s, 0);
                if result___186 != AVIF_RESULT_OK {
                    return result___186;
                }
                let mut current_block_1341: u64;
                let mut sampleCount: u32 = 0;
                let mut frameIndex_0: u32 = 0;
                while frameIndex_0 < (*(*encoder).data).frames.count {
                    let frame_0: *mut avifEncoderFrame = (*(*encoder).data)
                        .frames
                        .frame
                        .offset(frameIndex_0 as isize);
                    sampleCount = sampleCount.wrapping_add(1);
                    if frameIndex_0 < (*(*encoder).data).frames.count.wrapping_sub(1) {
                        let nextFrame: *mut avifEncoderFrame = (*(*encoder).data)
                            .frames
                            .frame
                            .offset(frameIndex_0.wrapping_add(1) as isize);
                        if (*frame_0).durationInTimescales == (*nextFrame).durationInTimescales {
                            current_block_1341 = 2;
                        } else {
                            current_block_1341 = 3;
                        }
                    } else {
                        current_block_1341 = 3;
                    }
                    match current_block_1341 {
                        3 => {
                            let result___187: avifResult =
                                avifRWStreamWriteU32(&mut s, sampleCount);
                            if result___187 != AVIF_RESULT_OK {
                                return result___187;
                            }
                            let result___188: avifResult = avifRWStreamWriteU32(
                                &mut s,
                                (*frame_0).durationInTimescales as u32,
                            )
                                as avifResult;
                            if result___188 != AVIF_RESULT_OK {
                                return result___188;
                            }
                            sampleCount = 0;
                            sttsEntryCount = sttsEntryCount.wrapping_add(1);
                        }
                        _ => {}
                    }
                    frameIndex_0 = frameIndex_0.wrapping_add(1);
                }
                let prevOffset: usize = avifRWStreamOffset(&s);
                avifRWStreamSetOffset(&mut s, sttsEntryCountOffset);
                let result___189: avifResult = avifRWStreamWriteU32(&mut s, sttsEntryCount);
                if result___189 != AVIF_RESULT_OK {
                    return result___189;
                }
                avifRWStreamSetOffset(&mut s, prevOffset);
                let result___190: avifResult = avifRWStreamFinishBox(&mut s, stts);
                if result___190 != AVIF_RESULT_OK {
                    return result___190;
                }
                let mut stsc: avifBoxMarker = 0;
                let result___191: avifResult =
                    avifRWStreamWriteFullBox(&mut s, c"stsc".as_ptr(), 0, 0, 0, &mut stsc);
                if result___191 != AVIF_RESULT_OK {
                    return result___191;
                }
                let result___192: avifResult = avifRWStreamWriteU32(&mut s, 1);
                if result___192 != AVIF_RESULT_OK {
                    return result___192;
                }
                let result___193: avifResult = avifRWStreamWriteU32(&mut s, 1);
                if result___193 != AVIF_RESULT_OK {
                    return result___193;
                }
                let result___194: avifResult =
                    avifRWStreamWriteU32(&mut s, (*(*item_7).encodeOutput).samples.count);
                if result___194 != AVIF_RESULT_OK {
                    return result___194;
                }
                let result___195: avifResult = avifRWStreamWriteU32(&mut s, 1);
                if result___195 != AVIF_RESULT_OK {
                    return result___195;
                }
                let result___196: avifResult = avifRWStreamFinishBox(&mut s, stsc);
                if result___196 != AVIF_RESULT_OK {
                    return result___196;
                }
                let mut stsz: avifBoxMarker = 0;
                let result___197: avifResult =
                    avifRWStreamWriteFullBox(&mut s, c"stsz".as_ptr(), 0, 0, 0, &mut stsz);
                if result___197 != AVIF_RESULT_OK {
                    return result___197;
                }
                let result___198: avifResult = avifRWStreamWriteU32(&mut s, 0);
                if result___198 != AVIF_RESULT_OK {
                    return result___198;
                }
                let result___199: avifResult =
                    avifRWStreamWriteU32(&mut s, (*(*item_7).encodeOutput).samples.count);
                if result___199 != AVIF_RESULT_OK {
                    return result___199;
                }
                let mut sampleIndex_1: u32 = 0;
                while sampleIndex_1 < (*(*item_7).encodeOutput).samples.count {
                    let sample_0: *mut avifEncodeSample = (*(*item_7).encodeOutput)
                        .samples
                        .sample
                        .offset(sampleIndex_1 as isize);
                    let result___200: avifResult =
                        avifRWStreamWriteU32(&mut s, (*sample_0).data.size as u32) as avifResult;
                    if result___200 != AVIF_RESULT_OK {
                        return result___200;
                    }
                    sampleIndex_1 = sampleIndex_1.wrapping_add(1);
                }
                let result___201: avifResult = avifRWStreamFinishBox(&mut s, stsz);
                if result___201 != AVIF_RESULT_OK {
                    return result___201;
                }
                let mut stco: avifBoxMarker = 0;
                let result___202: avifResult =
                    avifRWStreamWriteFullBox(&mut s, c"stco".as_ptr(), 0, 0, 0, &mut stco);
                if result___202 != AVIF_RESULT_OK {
                    return result___202;
                }
                let result___203: avifResult = avifRWStreamWriteU32(&mut s, 1);
                if result___203 != AVIF_RESULT_OK {
                    return result___203;
                }
                let result___204: avifResult = avifEncoderItemAddMdatFixup(item_7, &s);
                if result___204 != AVIF_RESULT_OK {
                    return result___204;
                }
                let result___205: avifResult = avifRWStreamWriteU32(&mut s, 1);
                if result___205 != AVIF_RESULT_OK {
                    return result___205;
                }
                let result___206: avifResult = avifRWStreamFinishBox(&mut s, stco);
                if result___206 != AVIF_RESULT_OK {
                    return result___206;
                }
                let mut hasNonSyncSample: avifBool = AVIF_FALSE;
                let mut sampleIndex_2: u32 = 0;
                while sampleIndex_2 < (*(*item_7).encodeOutput).samples.count {
                    if (*(*(*item_7).encodeOutput)
                        .samples
                        .sample
                        .offset(sampleIndex_2 as isize))
                    .sync
                        == 0
                    {
                        hasNonSyncSample = AVIF_TRUE;
                        break;
                    } else {
                        sampleIndex_2 = sampleIndex_2.wrapping_add(1);
                    }
                }
                if hasNonSyncSample != 0 {
                    let mut stss: avifBoxMarker = 0;
                    let result___207: avifResult =
                        avifRWStreamWriteFullBox(&mut s, c"stss".as_ptr(), 0, 0, 0, &mut stss);
                    if result___207 != AVIF_RESULT_OK {
                        return result___207;
                    }
                    let result___208: avifResult = avifRWStreamWriteU32(&mut s, syncSamplesCount);
                    if result___208 != AVIF_RESULT_OK {
                        return result___208;
                    }
                    let mut sampleIndex_3: u32 = 0;
                    while sampleIndex_3 < (*(*item_7).encodeOutput).samples.count {
                        let sample_1: *mut avifEncodeSample = (*(*item_7).encodeOutput)
                            .samples
                            .sample
                            .offset(sampleIndex_3 as isize);
                        if (*sample_1).sync != 0 {
                            let result___209: avifResult =
                                avifRWStreamWriteU32(&mut s, sampleIndex_3.wrapping_add(1));
                            if result___209 != AVIF_RESULT_OK {
                                return result___209;
                            }
                        }
                        sampleIndex_3 = sampleIndex_3.wrapping_add(1);
                    }
                    let result___210: avifResult = avifRWStreamFinishBox(&mut s, stss);
                    if result___210 != AVIF_RESULT_OK {
                        return result___210;
                    }
                }
                let result___211: avifResult = avifRWStreamFinishBox(&mut s, stbl);
                if result___211 != AVIF_RESULT_OK {
                    return result___211;
                }
                let result___212: avifResult = avifRWStreamFinishBox(&mut s, minf);
                if result___212 != AVIF_RESULT_OK {
                    return result___212;
                }
                let result___213: avifResult = avifRWStreamFinishBox(&mut s, mdia);
                if result___213 != AVIF_RESULT_OK {
                    return result___213;
                }
                let result___214: avifResult = avifRWStreamFinishBox(&mut s, trak);
                if result___214 != AVIF_RESULT_OK {
                    return result___214;
                }
            }
            itemIndex_8 = itemIndex_8.wrapping_add(1);
        }
        let result___215: avifResult = avifRWStreamFinishBox(&mut s, moov);
        if result___215 != AVIF_RESULT_OK {
            return result___215;
        }
    }
    let mut layeredColorItems: avifEncoderItemReferenceArray = avifEncoderItemReferenceArray {
        ref_0: core::ptr::null_mut(),
        elementSize: 0,
        count: 0,
        capacity: 0,
    };
    let mut layeredAlphaItems: avifEncoderItemReferenceArray = avifEncoderItemReferenceArray {
        ref_0: core::ptr::null_mut(),
        elementSize: 0,
        count: 0,
        capacity: 0,
    };
    if avifArrayCreate(
        &mut layeredColorItems as *mut avifEncoderItemReferenceArray as *mut core::ffi::c_void,
        size_of::<avifEncoderItemReference>() as u32,
        1,
    ) == 0
    {
        result = AVIF_RESULT_OUT_OF_MEMORY;
    }
    if avifArrayCreate(
        &mut layeredAlphaItems as *mut avifEncoderItemReferenceArray as *mut core::ffi::c_void,
        size_of::<avifEncoderItemReference>() as u32,
        1,
    ) == 0
    {
        result = AVIF_RESULT_OUT_OF_MEMORY;
    }
    if result == AVIF_RESULT_OK {
        result = avifEncoderWriteMediaDataBox(
            encoder,
            &mut s,
            &mut layeredColorItems,
            &mut layeredAlphaItems,
        );
    }
    avifArrayDestroy(
        &mut layeredColorItems as *mut avifEncoderItemReferenceArray as *mut core::ffi::c_void,
    );
    avifArrayDestroy(
        &mut layeredAlphaItems as *mut avifEncoderItemReferenceArray as *mut core::ffi::c_void,
    );
    let result___216: avifResult = result;
    if result___216 != AVIF_RESULT_OK {
        return result___216;
    }
    avifRWStreamFinishWrite(&mut s);
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifEncoderWrite")]
pub unsafe extern "C" fn avifEncoderWrite(
    encoder: *mut avifEncoder,
    image: *const avifImage,
    output: *mut avifRWData,
) -> avifResult {
    let addImageResult: avifResult =
        avifEncoderAddImage(encoder, image, 1, AVIF_ADD_IMAGE_FLAG_SINGLE);
    if addImageResult != AVIF_RESULT_OK {
        return addImageResult;
    }
    avifEncoderFinish(encoder, output)
}
unsafe extern "C" fn writeCodecConfig(
    s: *mut avifRWStream,
    cfg: *const avifCodecConfigurationBox,
) -> avifResult {
    let av1COffset: usize = (*s).offset;
    let result__: avifResult = avifRWStreamWriteBits(s, 1, 1);
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    let result___0: avifResult = avifRWStreamWriteBits(s, 1, 7);
    if result___0 != AVIF_RESULT_OK {
        return result___0;
    }
    let result___1: avifResult =
        avifRWStreamWriteBits(s, (*cfg).seqProfile as u32, 3) as avifResult;
    if result___1 != AVIF_RESULT_OK {
        return result___1;
    }
    let result___2: avifResult =
        avifRWStreamWriteBits(s, (*cfg).seqLevelIdx0 as u32, 5) as avifResult;
    if result___2 != AVIF_RESULT_OK {
        return result___2;
    }
    let result___3: avifResult = avifRWStreamWriteBits(s, (*cfg).seqTier0 as u32, 1) as avifResult;
    if result___3 != AVIF_RESULT_OK {
        return result___3;
    }
    let result___4: avifResult =
        avifRWStreamWriteBits(s, (*cfg).highBitdepth as u32, 1) as avifResult;
    if result___4 != AVIF_RESULT_OK {
        return result___4;
    }
    let result___5: avifResult = avifRWStreamWriteBits(s, (*cfg).twelveBit as u32, 1) as avifResult;
    if result___5 != AVIF_RESULT_OK {
        return result___5;
    }
    let result___6: avifResult =
        avifRWStreamWriteBits(s, (*cfg).monochrome as u32, 1) as avifResult;
    if result___6 != AVIF_RESULT_OK {
        return result___6;
    }
    let result___7: avifResult =
        avifRWStreamWriteBits(s, (*cfg).chromaSubsamplingX as u32, 1) as avifResult;
    if result___7 != AVIF_RESULT_OK {
        return result___7;
    }
    let result___8: avifResult =
        avifRWStreamWriteBits(s, (*cfg).chromaSubsamplingY as u32, 1) as avifResult;
    if result___8 != AVIF_RESULT_OK {
        return result___8;
    }
    let result___9: avifResult =
        avifRWStreamWriteBits(s, (*cfg).chromaSamplePosition as u32, 2) as avifResult;
    if result___9 != AVIF_RESULT_OK {
        return result___9;
    }
    let result___10: avifResult = avifRWStreamWriteBits(s, 0, 3);
    if result___10 != AVIF_RESULT_OK {
        return result___10;
    }
    let result___11: avifResult = avifRWStreamWriteBits(s, 0, 1);
    if result___11 != AVIF_RESULT_OK {
        return result___11;
    }
    let result___12: avifResult = avifRWStreamWriteBits(s, 0, 4);
    if result___12 != AVIF_RESULT_OK {
        return result___12;
    }
    if ((*s).offset.wrapping_sub(av1COffset) != 4) {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn writeConfigBox(
    s: *mut avifRWStream,
    cfg: *const avifCodecConfigurationBox,
    configPropName: *const core::ffi::c_char,
) -> avifResult {
    let mut configBox: avifBoxMarker = 0;
    let result__: avifResult = avifRWStreamWriteBox(s, configPropName, 0, &mut configBox);
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    let result___0: avifResult = writeCodecConfig(s, cfg);
    if result___0 != AVIF_RESULT_OK {
        return result___0;
    }
    let result___1: avifResult = avifRWStreamFinishBox(s, configBox);
    if result___1 != AVIF_RESULT_OK {
        return result___1;
    }
    AVIF_RESULT_OK
}
