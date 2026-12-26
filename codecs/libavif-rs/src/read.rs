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
use crate::decode::image_index;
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

/// Calls `function` for a decoder with a file. Without one, the result is `no_file`, and the
/// diagnostics are cleared, as each function does it.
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
        if let Err(result) = image_index(frameIndex, (*decoder).imageCount) {
            return result;
        }
        let timing = data.image_timing(frameIndex, (*decoder).timescale);
        outTiming.write(timing.unwrap_or((*decoder).imageTiming));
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
    use crate::decoder::SampleTransform;
    use crate::image::{gain_map_defaults, Image, ImageBox};
    use crate::input::Sample;
    use crate::tiles::{Grid, Tile};

    const SIZE: u32 = 64;

    /// A codec that always returns the same samples.
    #[derive(Clone, Copy)]
    struct FixedCodec {
        value: u16,
        depth: u32,
        range: avifRange,
    }

    struct Frame {
        codec: FixedCodec,
        samples: Vec<u16>,
    }

    impl FixedCodec {
        fn create(self) -> Codec {
            // Two samples with 8 bits have the space of one with more.
            let value = match self.depth {
                8 => self.value * 0x101,
                _ => self.value,
            };
            let frame = Box::new(Frame {
                codec: self,
                samples: vec![value; (SIZE * SIZE) as usize],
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
                let samples = (*frame).samples.as_mut_ptr().cast::<u8>();
                let depth = (*frame).codec.depth;
                let row_bytes = if depth == 8 { SIZE } else { 2 * SIZE };
                avifImageFreePlanes(image, AVIF_PLANES_ALL);
                let image = &mut *image;
                (image.width, image.height, image.depth) = (SIZE, SIZE, depth);
                image.yuvRange = (*frame).codec.range;
                if is_alpha == AVIF_FALSE {
                    image.yuvFormat = AVIF_PIXEL_FORMAT_YUV400;
                    image.yuvPlanes[0] = samples;
                    image.yuvRowBytes[0] = row_bytes;
                    image.imageOwnsYUVPlanes = AVIF_FALSE;
                } else {
                    image.alphaPlane = samples;
                    image.alphaRowBytes = row_bytes;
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
        depth: 8,
        range: AVIF_RANGE_FULL,
    };

    unsafe fn sample(decoder: *mut avifDecoder, channel: avifChannelIndex, x: u32, y: u32) -> u16 {
        let channel = channel as i32;
        // SAFETY: the caller guarantees that the plane is there.
        unsafe {
            let image = (*decoder).image;
            let row_bytes = avifImagePlaneRowBytes(image, channel);
            let row = avifImagePlane(image, channel).add((y * row_bytes) as usize);
            match (*image).depth {
                8 => (*row.add(x as usize)).into(),
                _ => *row.cast::<u16>().add(x as usize),
            }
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
            ..FULL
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

    #[test]
    fn alpha_with_more_than_8_bits_gets_the_full_range() {
        let codec = |value, range| FixedCodec {
            value,
            depth: 10,
            range,
        };
        for (value, expected) in [(64, 0), (940, 1023)] {
            let tiles = [
                (AVIF_ITEM_COLOR, codec(700, AVIF_RANGE_FULL)),
                (AVIF_ITEM_ALPHA, codec(value, AVIF_RANGE_LIMITED)),
            ];
            with_tiles(&tiles, None, |decoder, _| unsafe {
                assert_eq!(avifDecoderNextImage(decoder), AVIF_RESULT_OK);
                assert_eq!(sample(decoder, AVIF_CHAN_Y, 63, 63), 700);
                assert_eq!(sample(decoder, AVIF_CHAN_A, 63, 63), expected);
            });
        }
    }

    #[test]
    fn a_sample_transform_combines_the_samples_of_its_inputs() {
        const INPUT: avifItemCategory = AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR;
        const INPUT_ALPHA: avifItemCategory = AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA;

        let token = |type_0, constant, inputImageItemIndex| avifSampleTransformToken {
            type_0,
            constant,
            inputImageItemIndex,
        };
        // Four times the first input, plus the second one
        let expression = [
            token(AVIF_SAMPLE_TRANSFORM_INPUT_IMAGE_ITEM_INDEX, 0, 1),
            token(AVIF_SAMPLE_TRANSFORM_CONSTANT, 4, 0),
            token(AVIF_SAMPLE_TRANSFORM_PRODUCT, 0, 0),
            token(AVIF_SAMPLE_TRANSFORM_INPUT_IMAGE_ITEM_INDEX, 0, 2),
            token(AVIF_SAMPLE_TRANSFORM_SUM, 0, 0),
        ];
        let grid = Grid {
            rows: 1,
            columns: 2,
            width: 100,
            height: 60,
        };
        for (grid, depth) in [(None, 8), (None, 10), (Some(grid), 8), (Some(grid), 10)] {
            let categories = [
                (AVIF_ITEM_COLOR, 50),
                (AVIF_ITEM_ALPHA, 60),
                (INPUT, 1),
                (INPUT_ALPHA, 3),
            ];
            let tile_count = if grid.is_some() { 2 } else { 1 };
            let tiles: Vec<_> = categories
                .iter()
                .flat_map(|&(category, value)| {
                    (0..tile_count).map(move |tile| {
                        let value = value + tile;
                        (category, FixedCodec { value, ..FULL })
                    })
                })
                .collect();
            with_tiles(&tiles, grid, |decoder, _| unsafe {
                (*(*decoder).data).sample_transform = Some(SampleTransform {
                    inputs: vec![AVIF_ITEM_COLOR, INPUT],
                    expression: expression.to_vec(),
                    depth,
                });
                assert_eq!(avifDecoderNextImage(decoder), AVIF_RESULT_OK);
                assert_eq!((*(*decoder).image).depth, depth);
                let samples = |x| [AVIF_CHAN_Y, AVIF_CHAN_A].map(|c| sample(decoder, c, x, 59));
                assert_eq!(samples(63), [201, 243]);
                if grid.is_some() {
                    assert_eq!(samples(64), [206, 248]);
                }
            });
        }
    }

    #[test]
    fn a_gain_map_can_limit_the_decoded_rows() {
        let tiles = [
            (AVIF_ITEM_COLOR, FULL),
            (AVIF_ITEM_GAIN_MAP, FixedCodec { value: 1, ..FULL }),
            (AVIF_ITEM_GAIN_MAP, FixedCodec { value: 2, ..FULL }),
        ];
        with_tiles(&tiles, None, |decoder, set_end| unsafe {
            (*(*decoder).data).tiles.info(AVIF_ITEM_GAIN_MAP).grid = Some(Grid {
                rows: 2,
                columns: 1,
                width: 64,
                height: 128,
            });
            let gain_map = ImageBox::new(64, 128, 0, AVIF_PIXEL_FORMAT_NONE).unwrap();
            Image::from_raw((*decoder).image)
                .set_gain_map(&gain_map_defaults(), &[], Some(gain_map))
                .unwrap();
            (*decoder).allowIncremental = AVIF_TRUE;
            for (end, result, row_count) in [
                (1, AVIF_RESULT_WAITING_ON_IO, 0),
                // Half of the gain map
                (2, AVIF_RESULT_WAITING_ON_IO, 32),
                (3, AVIF_RESULT_OK, 64),
            ] {
                set_end(end);
                assert_eq!(avifDecoderNextImage(decoder), result);
                assert_eq!(avifDecoderDecodedRowCount(decoder), row_count);
            }
            let gain_map = (*(*(*decoder).image).gainMap).image;
            for (y, expected) in [(0, 1), (63, 1), (64, 2), (127, 2)] {
                assert_eq!(*(*gain_map).yuvPlanes[0].add(y * SIZE as usize), expected);
            }
        });
    }

    #[test]
    fn a_seek_needs_new_codecs() {
        with_tiles(&[(AVIF_ITEM_COLOR, FULL)], None, |decoder, _| unsafe {
            let tiles = &raw mut (*(*decoder).data).tiles;
            for is_sync in [false, true] {
                let mut sample = Sample::in_file(1, 1);
                sample.is_sync = is_sync;
                (&mut (*tiles).list)[0].samples.push(sample);
            }
            (*decoder).imageCount = 3;
            // There is no decoder for this choice, so the test has to add the codecs.
            (*decoder).codecChoice = AVIF_CODEC_CHOICE_RAV1E;
            assert_eq!(avifDecoderNthImage(decoder, 1), AVIF_RESULT_OK);
            assert_eq!((*decoder).imageIndex, 1);
            assert_eq!(avifDecoderNthImage(decoder, 1), AVIF_RESULT_OK);

            for (value, frame) in [(7, 0), (8, 2)] {
                let result = avifDecoderNthImage(decoder, frame);
                assert_eq!(result, AVIF_RESULT_NO_CODEC_AVAILABLE);
                assert_eq!((*decoder).imageIndex, frame as i32 - 1);
                let codec = FixedCodec { value, ..FULL }.create();
                (*tiles).attach_codec(0, codec);
                assert_eq!(avifDecoderNthImage(decoder, frame), AVIF_RESULT_OK);
                assert_eq!((*decoder).imageIndex, frame as i32);
                assert_eq!(sample(decoder, AVIF_CHAN_Y, 63, 63), value);
            }
            let result = avifDecoderNthImage(decoder, 3);
            assert_eq!(result, AVIF_RESULT_NO_IMAGES_REMAINING);
        });
    }

    #[test]
    fn a_decoder_that_is_not_complete_returns_an_error() {
        let grid = Grid {
            rows: 2,
            columns: 1,
            width: 64,
            height: 128,
        };
        let tiles = [(AVIF_ITEM_COLOR, FULL); 2];
        // One of the codecs could not be created.
        with_tiles(&tiles, Some(grid), |decoder, _| unsafe {
            let tiles = &mut (*(*decoder).data).tiles;
            tiles.reset_codecs();
            tiles.attach_codec(0, FULL.create());
            for _ in 0..2 {
                let result = avifDecoderNextImage(decoder);
                assert_eq!(result, AVIF_RESULT_INTERNAL_ERROR);
            }
        });
        // A category has an old position, but the last one ends with the last tile.
        with_tiles(&tiles, Some(grid), |decoder, _| unsafe {
            (*(*decoder).data).tiles.info(AVIF_ITEM_COLOR).first_tile = 5;
            let result = avifDecoderNextImage(decoder);
            assert_eq!(result, AVIF_RESULT_INTERNAL_ERROR);
            assert_eq!(avifDecoderDecodedRowCount(decoder), 0);
        });
        with_tiles(&tiles, Some(grid), |decoder, _| unsafe {
            avifDecoderSetIO(decoder, ptr::null_mut());
            assert_eq!(avifDecoderNextImage(decoder), AVIF_RESULT_IO_NOT_SET);
        });
    }

    #[test]
    fn a_decoder_without_a_file_has_no_images() {
        // SAFETY: the decoder is valid, and there is no other pointer to it.
        unsafe {
            let decoder = avifDecoderCreate();
            assert_eq!(avifDecoderParse(decoder), AVIF_RESULT_IO_NOT_SET);
            assert_eq!(avifDecoderReset(decoder), AVIF_RESULT_OK);
            assert_eq!(avifDecoderNextImage(decoder), AVIF_RESULT_NO_CONTENT);
            assert_eq!(avifDecoderNthImage(decoder, 0), AVIF_RESULT_NO_CONTENT);
            let mut timing = (*decoder).imageTiming;
            let result = avifDecoderNthImageTiming(decoder, 0, &mut timing);
            assert_eq!(result, AVIF_RESULT_NO_CONTENT);
            let mut extent = avifExtent { offset: 0, size: 0 };
            let result = avifDecoderNthImageMaxExtent(decoder, 0, &mut extent);
            assert_eq!(result, AVIF_RESULT_NO_CONTENT);
            assert_eq!(avifDecoderIsKeyframe(decoder, 0), AVIF_FALSE);
            assert_eq!(avifDecoderNearestKeyframe(decoder, 1), 0);
            assert_eq!(avifDecoderDecodedRowCount(decoder), 0);
            avifDecoderDestroy(decoder);
        }
    }

    #[test]
    fn a_track_has_a_length_even_if_its_images_are_not_wanted() {
        let file = include_bytes!("../upstream/libavif/tests/data/colors-animated-8bpc.avif");
        for content in [
            AVIF_IMAGE_CONTENT_COLOR,
            AVIF_IMAGE_CONTENT_NONE,
            AVIF_IMAGE_CONTENT_GAIN_MAP,
        ] {
            // SAFETY: the decoder is valid, and there is no other pointer to it.
            unsafe {
                let decoder = avifDecoderCreate();
                let result = avifDecoderSetIOMemory(decoder, file.as_ptr(), file.len());
                assert_eq!(result, AVIF_RESULT_OK);
                (*decoder).imageContentToDecode = content;
                assert_eq!(avifDecoderParse(decoder), AVIF_RESULT_OK);
                assert_eq!((*decoder).imageCount, 5);
                assert_eq!((*(*decoder).image).width, 150);
                let mut timing = (*decoder).imageTiming;
                let result = avifDecoderNthImageTiming(decoder, 4, &mut timing);
                assert_eq!(result, AVIF_RESULT_OK);
                assert_eq!(timing.timescale, (*decoder).timescale);
                assert_ne!(timing.ptsInTimescales, 0);
                if content != AVIF_IMAGE_CONTENT_COLOR {
                    assert_eq!(avifDecoderNextImage(decoder), AVIF_RESULT_NO_CONTENT);
                }
                avifDecoderDestroy(decoder);
            }
        }
    }
}
