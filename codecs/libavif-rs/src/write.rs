// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/write.c.

//! The functions of the C API that write files. The encoder is in `encoder.rs`.
//!
//! As in C, an `encoder` must come from [`avifEncoderCreate`], and an `encodeOutput` from
//! [`avifCodecEncodeOutputCreate`]. Another thread must not use them at the same time. All
//! other pointers must be valid too.

#![warn(unused, unsafe_op_in_unsafe_fn, clippy::all)]
#![allow(clippy::missing_safety_doc)] // See above.

use core::ffi::c_char;
use core::{mem, ptr};

use crate::avif::{
    avifCodecSpecificOptionsCreate, avifCodecSpecificOptionsDestroy, avifCodecSpecificOptionsSet,
};
use crate::c_api::{avifDiagnosticsClearError, status};
use crate::cells::Cells;
use crate::encoder::{tile_configuration, Encoder, EncoderData};
use crate::finish::{finish, FileSettings};
use crate::input::SharedDiagnostics;
use crate::mem::{avifAlloc, avifFree, try_box};
use crate::rawdata::{avifRWDataFree, avifRWDataSet, GrowableBuffer};
use crate::source::ImageView;
use crate::stream::Writer;
use crate::types::*;
use crate::utils::{avifArrayCreate, avifArrayDestroy, avifArrayPop, avifArrayPush};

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
    let (rows_log2, columns_log2) = tile_configuration(threads, width, height);
    // SAFETY: the caller guarantees it.
    unsafe {
        *tileRowsLog2 = rows_log2;
        *tileColsLog2 = columns_log2;
    }
}

/// Returns null if there is no memory.
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifCodecEncodeOutputCreate"
)]
pub unsafe extern "C" fn avifCodecEncodeOutputCreate() -> *mut avifCodecEncodeOutput {
    // SAFETY: the memory has the size of an output, whose array gets its values here.
    unsafe {
        let output = avifAlloc(size_of::<avifCodecEncodeOutput>()).cast::<avifCodecEncodeOutput>();
        if output.is_null() {
            return output;
        }
        output.write(mem::zeroed());
        let samples = (&raw mut (*output).samples).cast();
        if avifArrayCreate(samples, size_of::<avifEncodeSample>() as u32, 1) == AVIF_FALSE {
            avifFree(output.cast());
            return ptr::null_mut();
        }
        output
    }
}

/// Copies the data of a sample.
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
    // SAFETY: a new element of the array is zero, which is valid for an empty sample.
    unsafe {
        let samples = (&raw mut (*encodeOutput).samples).cast();
        let sample = avifArrayPush(samples).cast::<avifEncodeSample>();
        if sample.is_null() {
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        let result = avifRWDataSet(&raw mut (*sample).data, data, len);
        if result == AVIF_RESULT_OK {
            (*sample).sync = sync;
        } else {
            avifArrayPop(samples);
        }
        result
    }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifCodecEncodeOutputDestroy"
)]
pub unsafe extern "C" fn avifCodecEncodeOutputDestroy(encodeOutput: *mut avifCodecEncodeOutput) {
    // SAFETY: the samples and their data belong to the output.
    unsafe {
        let samples = &raw mut (*encodeOutput).samples;
        for index in 0..(*samples).count as usize {
            avifRWDataFree(&raw mut (*(*samples).sample.add(index)).data);
        }
        avifArrayDestroy(samples.cast());
        avifFree(encodeOutput.cast());
    }
}

/// Returns null if there is no memory.
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifEncoderCreate")]
pub unsafe extern "C" fn avifEncoderCreate() -> *mut avifEncoder {
    const NOT_SCALED: avifFraction = avifFraction { n: 1, d: 1 };

    // SAFETY: zeros are valid for all fields, and the memory has the size of an encoder.
    unsafe {
        let encoder = avifAlloc(size_of::<avifEncoder>()).cast::<avifEncoder>();
        if encoder.is_null() {
            return encoder;
        }
        let data = EncoderData::new().ok().and_then(try_box);
        encoder.write(avifEncoder {
            maxThreads: 1,
            speed: AVIF_SPEED_DEFAULT,
            timescale: 1,
            repetitionCount: AVIF_REPETITION_COUNT_INFINITE,
            quality: AVIF_QUALITY_DEFAULT,
            qualityAlpha: AVIF_QUALITY_DEFAULT,
            qualityGainMap: AVIF_QUALITY_DEFAULT,
            minQuantizer: AVIF_QUANTIZER_BEST_QUALITY,
            maxQuantizer: AVIF_QUANTIZER_WORST_QUALITY,
            minQuantizerAlpha: AVIF_QUANTIZER_BEST_QUALITY,
            maxQuantizerAlpha: AVIF_QUANTIZER_WORST_QUALITY,
            scalingMode: avifScalingMode {
                horizontal: NOT_SCALED,
                vertical: NOT_SCALED,
            },
            data: data.map_or(ptr::null_mut(), Box::into_raw),
            csOptions: avifCodecSpecificOptionsCreate(),
            ..mem::zeroed()
        });
        if (*encoder).data.is_null() || (*encoder).csOptions.is_null() {
            avifEncoderDestroy(encoder);
            return ptr::null_mut();
        }
        encoder
    }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifEncoderDestroy")]
pub unsafe extern "C" fn avifEncoderDestroy(encoder: *mut avifEncoder) {
    // SAFETY: the data and the options belong to the encoder. The data comes from a box, and
    // its codecs have pointers to the options.
    unsafe {
        if !(*encoder).data.is_null() {
            drop(Box::from_raw((*encoder).data));
        }
        if !(*encoder).csOptions.is_null() {
            avifCodecSpecificOptionsDestroy((*encoder).csOptions);
        }
        avifFree(encoder.cast());
    }
}

/// A `value` of null removes the option.
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifEncoderSetCodecSpecificOption"
)]
pub unsafe extern "C" fn avifEncoderSetCodecSpecificOption(
    encoder: *mut avifEncoder,
    key: *const c_char,
    value: *const c_char,
) -> avifResult {
    // SAFETY: the options belong to the encoder. The caller guarantees the rest.
    unsafe { avifCodecSpecificOptionsSet((*encoder).csOptions, key, value) }
}

/// The size of the gain map in the file, after [`avifEncoderFinish`].
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifEncoderGetGainMapSizeBytes"
)]
pub unsafe extern "C" fn avifEncoderGetGainMapSizeBytes(encoder: *mut avifEncoder) -> usize {
    // SAFETY: the data belongs to the encoder.
    unsafe { (*(*encoder).data).gain_map_size }
}

/// Adds an image that has `columns` times `rows` cells.
///
/// # Safety
///
/// `images` must point to pointers to the cells. See [`ImageView::new`] for them.
unsafe fn add_image(
    encoder: *mut avifEncoder,
    (columns, rows): (u32, u32),
    images: *const *const avifImage,
    duration: u64,
    flags: avifAddImageFlags,
) -> Result<(), avifResult> {
    // SAFETY: the caller guarantees it.
    unsafe {
        let images = ImageView::from_array(images, columns as usize * rows as usize);
        let cells = Cells::new(columns, rows, images)?;
        Encoder::from_raw(encoder, cells.first().size()).add_image(&cells, duration, flags)
    }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifEncoderAddImage")]
pub unsafe extern "C" fn avifEncoderAddImage(
    encoder: *mut avifEncoder,
    image: *const avifImage,
    durationInTimescales: u64,
    addImageFlags: avifAddImageFlags,
) -> avifResult {
    // SAFETY: the caller guarantees it.
    unsafe {
        avifDiagnosticsClearError(&raw mut (*encoder).diag);
        status(add_image(
            encoder,
            (1, 1),
            &image,
            durationInTimescales,
            addImageFlags,
        ))
    }
}

/// `cellImages` has the cells of the first row, then those of the second one, and so on.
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
    // SAFETY: the caller guarantees it.
    unsafe {
        avifDiagnosticsClearError(&raw mut (*encoder).diag);
        // The number of references from an item to others has 16 bits in the file.
        let sizes = 1..=256;
        if !sizes.contains(&gridCols) || !sizes.contains(&gridRows) || gridCols * gridRows > 65535 {
            return AVIF_RESULT_INVALID_IMAGE_GRID;
        }
        if (*encoder).extraLayerCount == 0 {
            // There are no sequences of grids.
            addImageFlags |= AVIF_ADD_IMAGE_FLAG_SINGLE;
        }
        let grid = (gridCols, gridRows);
        status(add_image(encoder, grid, cellImages, 1, addImageFlags))
    }
}

/// Replaces the content of `output`.
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifEncoderFinish")]
pub unsafe extern "C" fn avifEncoderFinish(
    encoder: *mut avifEncoder,
    output: *mut avifRWData,
) -> avifResult {
    // SAFETY: the caller guarantees it. The data belongs to the encoder.
    unsafe {
        let mut diag = SharedDiagnostics::new(&raw mut (*encoder).diag);
        avifDiagnosticsClearError(diag.as_ptr());
        let settings = FileSettings::new(&*encoder);
        status(finish(
            &mut *(*encoder).data,
            &settings,
            &mut diag,
            &mut (*encoder).ioStats,
            &mut Writer::new(GrowableBuffer::new(&mut *output, 0)),
        ))
    }
}

/// Makes a file with only one image.
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifEncoderWrite")]
pub unsafe extern "C" fn avifEncoderWrite(
    encoder: *mut avifEncoder,
    image: *const avifImage,
    output: *mut avifRWData,
) -> avifResult {
    // SAFETY: the caller guarantees it.
    unsafe {
        match avifEncoderAddImage(encoder, image, 1, AVIF_ADD_IMAGE_FLAG_SINGLE) {
            AVIF_RESULT_OK => avifEncoderFinish(encoder, output),
            error => error,
        }
    }
}
