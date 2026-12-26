// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/read.c.

//! The functions of the C API that read files. The decoder is in `decoder.rs`.
//!
//! As in C, a `decoder` must come from [`avifDecoderCreate`], and another thread must not
//! use it at the same time. All other pointers must be valid too, unless a function says
//! that they can be null.

#![warn(unused, unsafe_op_in_unsafe_fn, clippy::all)]
#![allow(clippy::missing_safety_doc)] // See above.

use core::ffi::c_char;
use core::{mem, ptr};

use crate::avif::avifImageCopy;
use crate::boxes;
use crate::c_api::{avifDiagnosticsClearError, status};
use crate::decoder::{check_content, destroy_image, Decoder, DecoderData};
use crate::input::{Input, SharedDiagnostics};
use crate::io::{avifIOCreateFileReader, avifIOCreateMemoryReader, avifIODestroy};
use crate::mem::{avifAlloc, avifFree, try_box};
use crate::types::*;

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifPeekCompatibleFileType"
)]
pub unsafe extern "C" fn avifPeekCompatibleFileType(input: *const avifROData) -> avifBool {
    // SAFETY: the caller guarantees it.
    let data = unsafe { (*input).as_slice() };
    boxes::is_compatible_file(data).into()
}

/// Returns null if there is no memory.
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDecoderCreate")]
pub unsafe extern "C" fn avifDecoderCreate() -> *mut avifDecoder {
    // SAFETY: zeros are valid for all fields, and the memory has the size of a decoder.
    unsafe {
        let decoder = avifAlloc(size_of::<avifDecoder>()).cast::<avifDecoder>();
        if !decoder.is_null() {
            decoder.write(avifDecoder {
                maxThreads: 1,
                imageSizeLimit: AVIF_DEFAULT_IMAGE_SIZE_LIMIT as u32,
                imageDimensionLimit: AVIF_DEFAULT_IMAGE_DIMENSION_LIMIT as u32,
                imageCountLimit: AVIF_DEFAULT_IMAGE_COUNT_LIMIT as u32,
                strictFlags: AVIF_STRICT_ENABLED,
                imageContentToDecode: AVIF_IMAGE_CONTENT_DECODE_DEFAULT,
                ..mem::zeroed()
            });
        }
        decoder
    }
}

/// Destroys what came from the last file.
unsafe fn clean_up(decoder: *mut avifDecoder) {
    // SAFETY: the data and the image belong to the decoder. `avifDecoderParse` makes the
    // data with a box.
    unsafe {
        let data = mem::replace(&mut (*decoder).data, ptr::null_mut());
        if !data.is_null() {
            drop(Box::from_raw(data));
        }
        destroy_image(mem::replace(&mut (*decoder).image, ptr::null_mut()));
        avifDiagnosticsClearError(&raw mut (*decoder).diag);
    }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDecoderDestroy")]
pub unsafe extern "C" fn avifDecoderDestroy(decoder: *mut avifDecoder) {
    // SAFETY: the reader and the memory belong to the decoder.
    unsafe {
        clean_up(decoder);
        avifIODestroy((*decoder).io);
        avifFree(decoder.cast());
    }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDecoderSetSource")]
pub unsafe extern "C" fn avifDecoderSetSource(
    decoder: *mut avifDecoder,
    source: avifDecoderSource,
) -> avifResult {
    // SAFETY: the caller guarantees it.
    unsafe {
        (*decoder).requestedSource = source;
        avifDecoderReset(decoder)
    }
}

/// The decoder owns `io` from here on. It can be null.
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDecoderSetIO")]
pub unsafe extern "C" fn avifDecoderSetIO(decoder: *mut avifDecoder, io: *mut avifIO) {
    // SAFETY: the old reader belongs to the decoder.
    unsafe {
        avifIODestroy((*decoder).io);
        (*decoder).io = io;
    }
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
    // SAFETY: the caller guarantees it, and that the memory outlives the reader.
    unsafe {
        let io = avifIOCreateMemoryReader(data, size);
        if io.is_null() {
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        avifDecoderSetIO(decoder, io);
    }
    AVIF_RESULT_OK
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDecoderSetIOFile")]
pub unsafe extern "C" fn avifDecoderSetIOFile(
    decoder: *mut avifDecoder,
    filename: *const c_char,
) -> avifResult {
    // SAFETY: the caller guarantees it.
    unsafe {
        let io = avifIOCreateFileReader(filename);
        if io.is_null() {
            return AVIF_RESULT_IO_ERROR;
        }
        avifDecoderSetIO(decoder, io);
    }
    AVIF_RESULT_OK
}

/// Stores the part of the file that the decoder needs for an image.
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
    // SAFETY: the caller guarantees it.
    unsafe {
        let Some(data) = (*decoder).data.as_ref() else {
            return AVIF_RESULT_NO_CONTENT;
        };
        outExtent.write(avifExtent { offset: 0, size: 0 });
        status(data.add_image_extent(frameIndex, &mut *outExtent))
    }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDecoderParse")]
pub unsafe extern "C" fn avifDecoderParse(decoder: *mut avifDecoder) -> avifResult {
    // SAFETY: the caller guarantees it.
    unsafe {
        let mut diag = SharedDiagnostics::new(&raw mut (*decoder).diag);
        diag.clear();
        if let Err(result) = check_content((*decoder).imageContentToDecode, &mut diag) {
            return result;
        }
        if !Input::new((*decoder).io).can_read() {
            return AVIF_RESULT_IO_NOT_SET;
        }
        clean_up(decoder);
        let Some(data) = try_box(DecoderData::default()) else {
            return AVIF_RESULT_OUT_OF_MEMORY;
        };
        (*decoder).data = Box::into_raw(data);
        with_file(decoder, AVIF_RESULT_INTERNAL_ERROR, Decoder::parse)
    }
}

/// Calls `function`, which clears the diagnostics. `no_file` is the result if there is no
/// parsed file.
unsafe fn with_file<'a>(
    decoder: *mut avifDecoder,
    no_file: avifResult,
    function: impl FnOnce(&mut Decoder<'a>) -> Result<(), avifResult>,
) -> avifResult {
    // SAFETY: the caller guarantees it.
    unsafe {
        match Decoder::from_raw(decoder) {
            Some(mut decoder) => status(function(&mut decoder)),
            None => {
                avifDiagnosticsClearError(&raw mut (*decoder).diag);
                no_file
            }
        }
    }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDecoderReset")]
pub unsafe extern "C" fn avifDecoderReset(decoder: *mut avifDecoder) -> avifResult {
    // SAFETY: the caller guarantees it.
    unsafe { with_file(decoder, AVIF_RESULT_OK, Decoder::reset) }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDecoderNextImage")]
pub unsafe extern "C" fn avifDecoderNextImage(decoder: *mut avifDecoder) -> avifResult {
    // SAFETY: the caller guarantees it.
    unsafe { with_file(decoder, AVIF_RESULT_NO_CONTENT, Decoder::next_image) }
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
    // SAFETY: the caller guarantees it. `outTiming` can be a field of the decoder, so there
    // is no reference to it.
    unsafe {
        let Some(data) = (*decoder).data.as_ref() else {
            return AVIF_RESULT_NO_CONTENT;
        };
        match data.image_timing(&*decoder, frameIndex) {
            Ok(timing) => outTiming.write(timing),
            Err(result) => return result,
        }
    }
    AVIF_RESULT_OK
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDecoderNthImage")]
pub unsafe extern "C" fn avifDecoderNthImage(
    decoder: *mut avifDecoder,
    frameIndex: u32,
) -> avifResult {
    // SAFETY: the caller guarantees it.
    unsafe {
        with_file(decoder, AVIF_RESULT_NO_CONTENT, |decoder| {
            decoder.nth_image(frameIndex)
        })
    }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDecoderIsKeyframe")]
pub unsafe extern "C" fn avifDecoderIsKeyframe(
    decoder: *const avifDecoder,
    frameIndex: u32,
) -> avifBool {
    // SAFETY: the caller guarantees it.
    let data = unsafe { (*decoder).data.as_ref() };
    data.is_some_and(|data| data.tiles.is_keyframe(frameIndex as usize))
        .into()
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifDecoderNearestKeyframe"
)]
pub unsafe extern "C" fn avifDecoderNearestKeyframe(
    decoder: *const avifDecoder,
    frameIndex: u32,
) -> u32 {
    // SAFETY: the caller guarantees it.
    let data = unsafe { (*decoder).data.as_ref() };
    data.map_or(0, |data| data.tiles.nearest_keyframe(frameIndex))
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifDecoderDecodedRowCount"
)]
pub unsafe extern "C" fn avifDecoderDecodedRowCount(decoder: *const avifDecoder) -> u32 {
    // SAFETY: the caller guarantees it. The image owns its gain map.
    unsafe {
        let (Some(data), Some(image)) = ((*decoder).data.as_ref(), (*decoder).image.as_ref())
        else {
            return 0;
        };
        let gain_map = image.gainMap.as_ref();
        let gain_map = gain_map.and_then(|gain_map| gain_map.image.as_ref());
        data.decoded_row_count(image, gain_map)
    }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDecoderRead")]
pub unsafe extern "C" fn avifDecoderRead(
    decoder: *mut avifDecoder,
    image: *mut avifImage,
) -> avifResult {
    // SAFETY: the caller guarantees it.
    unsafe {
        let mut result = avifDecoderParse(decoder);
        if result == AVIF_RESULT_OK {
            result = avifDecoderNextImage(decoder);
        }
        if result == AVIF_RESULT_OK {
            result = avifImageCopy(image, (*decoder).image, AVIF_PLANES_ALL);
        }
        result
    }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDecoderReadMemory")]
pub unsafe extern "C" fn avifDecoderReadMemory(
    decoder: *mut avifDecoder,
    image: *mut avifImage,
    data: *const u8,
    size: usize,
) -> avifResult {
    // SAFETY: the caller guarantees it.
    unsafe {
        avifDiagnosticsClearError(&raw mut (*decoder).diag);
        match avifDecoderSetIOMemory(decoder, data, size) {
            AVIF_RESULT_OK => avifDecoderRead(decoder, image),
            result => result,
        }
    }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDecoderReadFile")]
pub unsafe extern "C" fn avifDecoderReadFile(
    decoder: *mut avifDecoder,
    image: *mut avifImage,
    filename: *const c_char,
) -> avifResult {
    // SAFETY: the caller guarantees it.
    unsafe {
        avifDiagnosticsClearError(&raw mut (*decoder).diag);
        match avifDecoderSetIOFile(decoder, filename) {
            AVIF_RESULT_OK => avifDecoderRead(decoder, image),
            result => result,
        }
    }
}

#[cfg(test)]
mod tests {
    use core::ptr::NonNull;

    use super::*;
    use crate::avif::{avifImageFreePlanes, avifImagePlane, avifImagePlaneRowBytes};
    use crate::codec::Codec;
    use crate::image::ImageBox;
    use crate::input::Sample;
    use crate::tiles::{Grid, Tile};

    const SIZE: u32 = 64;

    /// A codec that always returns the same samples.
    #[derive(Clone, Copy)]
    struct FixedCodec {
        value: u8,
        range: avifRange,
    }

    struct Frame {
        codec: FixedCodec,
        samples: Vec<u8>,
    }

    impl FixedCodec {
        fn create(self) -> Codec {
            let frame = Box::new(Frame {
                codec: self,
                samples: vec![self.value; (SIZE * SIZE) as usize],
            });
            // SAFETY: `avifCodecDestroy` frees the memory, and calls `destroy` for the frame.
            unsafe {
                let codec = avifAlloc(size_of::<avifCodec>()).cast::<avifCodec>();
                codec.write(avifCodec {
                    internal: Box::into_raw(frame).cast(),
                    getNextImage: Some(Self::decode),
                    destroyInternal: Some(Self::destroy),
                    ..mem::zeroed()
                });
                Codec::from_raw(NonNull::new(codec).unwrap())
            }
        }

        unsafe extern "C" fn decode(
            codec: *mut avifCodec,
            _: *const avifDecodeSample,
            is_alpha: avifBool,
            is_limited_range_alpha: *mut avifBool,
            image: *mut avifImage,
        ) -> avifBool {
            // SAFETY: `Codec::decode` passes valid pointers, and `create` made the frame.
            unsafe {
                let frame = (*codec).internal.cast::<Frame>();
                let samples = (*frame).samples.as_mut_ptr();
                avifImageFreePlanes(image, AVIF_PLANES_ALL);
                let image = &mut *image;
                (image.width, image.height, image.depth) = (SIZE, SIZE, 8);
                image.yuvRange = (*frame).codec.range;
                if is_alpha == AVIF_FALSE {
                    image.yuvFormat = AVIF_PIXEL_FORMAT_YUV400;
                    image.yuvPlanes[0] = samples;
                    image.yuvRowBytes[0] = SIZE;
                    image.imageOwnsYUVPlanes = AVIF_FALSE;
                } else {
                    image.alphaPlane = samples;
                    image.alphaRowBytes = SIZE;
                    image.imageOwnsAlphaPlane = AVIF_FALSE;
                    *is_limited_range_alpha = (image.yuvRange == AVIF_RANGE_LIMITED).into();
                }
            }
            AVIF_TRUE
        }

        unsafe extern "C" fn destroy(codec: *mut avifCodec) {
            // SAFETY: `create` made the frame.
            unsafe { drop(Box::from_raw((*codec).internal.cast::<Frame>())) };
        }
    }

    /// Has data up to the offset that `data` points to.
    unsafe extern "C" fn read_available(
        io: *mut avifIO,
        _: u32,
        offset: u64,
        size: usize,
        out: *mut avifROData,
    ) -> avifResult {
        static FILE: [u8; 16] = [0; 16];
        // SAFETY: the test keeps the end valid, and `Input::read` passes valid pointers.
        unsafe {
            if offset + size as u64 > *(*io).data.cast::<u64>() {
                return AVIF_RESULT_WAITING_ON_IO;
            }
            (*out).data = &raw const FILE[offset as usize];
            (*out).size = size;
        }
        AVIF_RESULT_OK
    }

    /// Calls `test` with a decoder for tiles that have one byte of data each.
    fn with_tiles(
        tiles: &[(avifItemCategory, FixedCodec)],
        grid: Option<Grid>,
        test: impl Fn(*mut avifDecoder, &dyn Fn(u64)),
    ) {
        let mut data = DecoderData::default();
        for &(category, _) in tiles {
            let mut tile = Tile::new(category, AVIF_CODEC_TYPE_AV1, SIZE, SIZE, 0).unwrap();
            let offset = data.tiles.list.len() as u64;
            tile.samples.push(Sample::in_file(offset, 1));
            data.tiles.push(tile).unwrap();
            data.tiles.info(category).tile_count += 1;
            data.tiles.info(category).grid = grid;
        }
        data.tiles.set_positions();
        for (index, (_, codec)) in tiles.iter().enumerate() {
            data.tiles.attach_codec(index, codec.create());
        }
        let end = Box::into_raw(Box::new(u64::MAX));
        // SAFETY: all pointers are valid until the end of the function.
        unsafe {
            let mut io = avifIO {
                read: Some(read_available),
                persistent: AVIF_TRUE,
                data: end.cast(),
                ..mem::zeroed()
            };
            let decoder = avifDecoderCreate();
            (*decoder).io = &mut io;
            (*decoder).data = Box::into_raw(Box::new(data));
            (*decoder).imageIndex = -1;
            (*decoder).imageCount = 1;
            let size = grid.map_or((SIZE, SIZE), |grid| (grid.width, grid.height));
            let image = ImageBox::new(size.0, size.1, 8, AVIF_PIXEL_FORMAT_YUV400);
            (*decoder).image = image.unwrap().into_raw();
            test(decoder, &|new_end| *end = new_end);
            avifDecoderDestroy(decoder);
            drop(Box::from_raw(end));
        }
    }

    const FULL: FixedCodec = FixedCodec {
        value: 200,
        range: AVIF_RANGE_FULL,
    };

    unsafe fn sample(decoder: *mut avifDecoder, channel: avifChannelIndex, x: u32, y: u32) -> u8 {
        let channel = channel as i32;
        // SAFETY: the caller guarantees that the plane is there.
        unsafe {
            let image = (*decoder).image;
            let row_bytes = avifImagePlaneRowBytes(image, channel);
            *avifImagePlane(image, channel).add((y * row_bytes + x) as usize)
        }
    }

    #[test]
    fn a_grid_joins_its_tiles_and_cuts_the_last_ones() {
        let grid = Grid {
            rows: 1,
            columns: 2,
            width: 100,
            height: 60,
        };
        let limited = |value| FixedCodec {
            value,
            range: AVIF_RANGE_LIMITED,
        };
        let tiles = [
            (AVIF_ITEM_COLOR, FixedCodec { value: 1, ..FULL }),
            (AVIF_ITEM_COLOR, FixedCodec { value: 2, ..FULL }),
            (AVIF_ITEM_ALPHA, limited(16)),
            (AVIF_ITEM_ALPHA, limited(235)),
        ];
        with_tiles(&tiles, Some(grid), |decoder, _| unsafe {
            assert_eq!(avifDecoderNextImage(decoder), AVIF_RESULT_OK);
            assert_eq!((*decoder).imageIndex, 0);
            for (x, color, alpha) in [(0, 1, 0), (63, 1, 0), (64, 2, 255), (99, 2, 255)] {
                assert_eq!(sample(decoder, AVIF_CHAN_Y, x, 59), color);
                assert_eq!(sample(decoder, AVIF_CHAN_A, x, 59), alpha);
            }
        });
    }

    #[test]
    fn an_image_without_a_grid_has_the_planes_of_the_codec() {
        let tiles = [(AVIF_ITEM_COLOR, FULL), (AVIF_ITEM_ALPHA, FULL)];
        with_tiles(&tiles, None, |decoder, _| unsafe {
            assert_eq!(avifDecoderNextImage(decoder), AVIF_RESULT_OK);
            assert_eq!((*(*decoder).image).imageOwnsYUVPlanes, AVIF_FALSE);
            assert_eq!(sample(decoder, AVIF_CHAN_Y, 63, 63), 200);
            assert_eq!(sample(decoder, AVIF_CHAN_A, 63, 63), 200);
        });
    }

    #[test]
    fn a_tile_that_does_not_fit_is_not_skipped_by_the_next_call() {
        let grid = Grid {
            rows: 2,
            columns: 1,
            width: 64,
            height: 128,
        };
        let limited = FixedCodec {
            range: AVIF_RANGE_LIMITED,
            ..FULL
        };
        let tiles = [(AVIF_ITEM_COLOR, FULL), (AVIF_ITEM_COLOR, limited)];
        with_tiles(&tiles, Some(grid), |decoder, _| unsafe {
            for _ in 0..2 {
                let result = avifDecoderNextImage(decoder);
                assert_eq!(result, AVIF_RESULT_INVALID_IMAGE_GRID);
                assert_eq!((*decoder).imageIndex, -1);
                assert_eq!(avifDecoderDecodedRowCount(decoder), 64);
            }
        });

        // The alpha image has another size.
        let tiles = [(AVIF_ITEM_COLOR, FULL), (AVIF_ITEM_ALPHA, FULL)];
        with_tiles(&tiles, None, |decoder, _| unsafe {
            let data = &mut *(*decoder).data;
            data.tiles.list[1].width = 32;
            for _ in 0..2 {
                let result = avifDecoderNextImage(decoder);
                assert_eq!(result, AVIF_RESULT_DECODE_ALPHA_FAILED);
            }
        });
    }

    #[test]
    fn an_image_can_grow_with_its_data() {
        let grid = Grid {
            rows: 2,
            columns: 1,
            width: 64,
            height: 100,
        };
        let tiles = [
            (AVIF_ITEM_COLOR, FULL),
            (AVIF_ITEM_COLOR, FixedCodec { value: 7, ..FULL }),
        ];
        with_tiles(&tiles, Some(grid), |decoder, set_end| unsafe {
            set_end(1);
            let result = avifDecoderNextImage(decoder);
            assert_eq!(result, AVIF_RESULT_WAITING_ON_IO);
            assert_eq!(avifDecoderDecodedRowCount(decoder), 0);

            (*decoder).allowIncremental = AVIF_TRUE;
            let result = avifDecoderNextImage(decoder);
            assert_eq!(result, AVIF_RESULT_WAITING_ON_IO);
            assert_eq!((*decoder).imageIndex, -1);
            assert_eq!(avifDecoderDecodedRowCount(decoder), 64);
            assert_eq!(sample(decoder, AVIF_CHAN_Y, 0, 63), 200);

            set_end(2);
            assert_eq!(avifDecoderNthImage(decoder, 0), AVIF_RESULT_OK);
            assert_eq!(avifDecoderDecodedRowCount(decoder), 100);
            assert_eq!(sample(decoder, AVIF_CHAN_Y, 0, 63), 200);
            assert_eq!(sample(decoder, AVIF_CHAN_Y, 0, 64), 7);
        });
    }
}
