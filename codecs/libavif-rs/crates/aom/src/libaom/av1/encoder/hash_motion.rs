/*
 * Copyright (c) 2018, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/hash_motion.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc};
use crate::av1::encoder::hash::{av1_crc32c_calculator_init, av1_get_crc32c_value_c};
use crate::av1::encoder::types::*;
use crate::third_party::vector::vector::{
    aom_vector_begin, aom_vector_byte_size, aom_vector_destroy, aom_vector_push_back,
    aom_vector_setup,
};
use crate::types::*;

pub const kSrcBits: i32 = 16;
pub const kMaxAddr: i32 = 6 << kSrcBits;
pub const kMaxCandidatesPerHashBucket: i32 = 256;
unsafe extern "C-unwind" fn get_pixels_in_1D_char_array_by_block_2x2(
    y_src: *const u8,
    stride: i32,
    p_pixels_in1D: *mut u8,
) {
    let mut p_pel: *const u8 = y_src;
    let mut index: i32 = 0;
    let mut i: i32 = 0;
    while i < 2 {
        let mut j: i32 = 0;
        while j < 2 {
            let fresh1 = index;
            index = index + 1;
            *p_pixels_in1D.offset(fresh1 as isize) = *p_pel.offset(j as isize);
            j += 1;
        }
        p_pel = p_pel.offset(stride as isize);
        i += 1;
    }
}
unsafe extern "C-unwind" fn get_pixels_in_1D_short_array_by_block_2x2(
    y_src: *const u16,
    stride: i32,
    p_pixels_in1D: *mut u16,
) {
    let mut p_pel: *const u16 = y_src;
    let mut index: i32 = 0;
    let mut i: i32 = 0;
    while i < 2 {
        let mut j: i32 = 0;
        while j < 2 {
            let fresh2 = index;
            index = index + 1;
            *p_pixels_in1D.offset(fresh2 as isize) = *p_pel.offset(j as isize);
            j += 1;
        }
        p_pel = p_pel.offset(stride as isize);
        i += 1;
    }
}
extern "C-unwind" fn hash_block_size_to_index(block_size: i32) -> i32 {
    match block_size {
        4 => return 0,
        8 => return 1,
        16 => return 2,
        32 => return 3,
        64 => return 4,
        128 => return 5,
        _ => return -1,
    };
}
extern "C-unwind" fn get_identity_hash_value(a: u8, b: u8, c: u8, d: u8) -> u32 {
    return ((a as u32) << 24 as i32)
        .wrapping_add((b as u32) << 16 as i32)
        .wrapping_add((c as u32) << 8 as i32)
        .wrapping_add(d as u32);
}
extern "C-unwind" fn get_xor_hash_value_hbd(a: u16, b: u16, c: u16, d: u16) -> u32 {
    let mut result: u32 = 0;
    result = (((a as i32 & 0xff) as u32) << 24 as i32)
        .wrapping_add(((b as i32 & 0xff) as u32) << 16)
        .wrapping_add(((c as i32 & 0xff) as u32) << 8)
        .wrapping_add((d as i32 & 0xff) as u32);
    result ^= (((a as i32 & 0xff00) as u32) << 16 as i32)
        .wrapping_add(((b as i32 & 0xff00) as u32) << 8)
        .wrapping_add((c as i32 & 0xff00) as u32)
        .wrapping_add((d as i32 & 0xff00) as u32 >> 8);
    return result;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_hash_table_init")]
pub unsafe extern "C-unwind" fn av1_hash_table_init(intrabc_hash_info: *mut IntraBCHashInfo) {
    if (*intrabc_hash_info).crc_initialized == 0 {
        av1_crc32c_calculator_init(&raw mut (*intrabc_hash_info).crc_calculator);
        (*intrabc_hash_info).crc_initialized = 1;
    }
    (*intrabc_hash_info).intrabc_hash_table.p_lookup_table = 0 as *mut *mut Vector;
}
unsafe extern "C-unwind" fn clear_all(p_hash_table: *mut hash_table) {
    if ((*p_hash_table).p_lookup_table).is_null() {
        return;
    }
    let mut i: i32 = 0;
    while i < kMaxAddr {
        if !(*((*p_hash_table).p_lookup_table).offset(i as isize)).is_null() {
            aom_vector_destroy(*((*p_hash_table).p_lookup_table).offset(i as isize));
            aom_free(*((*p_hash_table).p_lookup_table).offset(i as isize) as *mut core::ffi::c_void);
            let fresh0 = &raw mut *((*p_hash_table).p_lookup_table).offset(i as isize);
            *fresh0 = 0 as *mut Vector;
        }
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_hash_table_destroy"
)]
pub unsafe extern "C-unwind" fn av1_hash_table_destroy(p_hash_table: *mut hash_table) {
    clear_all(p_hash_table);
    aom_free((*p_hash_table).p_lookup_table as *mut core::ffi::c_void);
    (*p_hash_table).p_lookup_table = 0 as *mut *mut Vector;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_hash_table_create")]
pub unsafe extern "C-unwind" fn av1_hash_table_create(p_hash_table: *mut hash_table) -> bool {
    if !((*p_hash_table).p_lookup_table).is_null() {
        clear_all(p_hash_table);
        return 1 != 0;
    }
    (*p_hash_table).p_lookup_table = aom_calloc(
        kMaxAddr as usize,
        ::core::mem::size_of::<*mut Vector>() as usize,
    ) as *mut *mut Vector;
    if ((*p_hash_table).p_lookup_table).is_null() {
        return 0 != 0;
    }
    return 1 != 0;
}
unsafe extern "C-unwind" fn hash_table_add_to_table(
    p_hash_table: *mut hash_table,
    hash_value: u32,
    curr_block_hash: *const block_hash,
) -> bool {
    if (*((*p_hash_table).p_lookup_table).offset(hash_value as isize)).is_null() {
        let fresh3 = &raw mut *((*p_hash_table).p_lookup_table).offset(hash_value as isize);
        *fresh3 = aom_malloc(::core::mem::size_of::<Vector>() as usize) as *mut Vector;
        if (*((*p_hash_table).p_lookup_table).offset(hash_value as isize)).is_null() {
            return 0 != 0;
        }
        if aom_vector_setup(
            *((*p_hash_table).p_lookup_table).offset(hash_value as isize),
            10 as usize,
            ::core::mem::size_of::<block_hash>() as usize,
        ) == VECTOR_ERROR
        {
            return 0 != 0;
        }
    }
    if aom_vector_byte_size(*((*p_hash_table).p_lookup_table).offset(hash_value as isize))
        < (kMaxCandidatesPerHashBucket as usize)
            .wrapping_mul(::core::mem::size_of::<block_hash>() as usize)
    {
        if aom_vector_push_back(
            *((*p_hash_table).p_lookup_table).offset(hash_value as isize),
            curr_block_hash as *mut core::ffi::c_void,
        ) == VECTOR_ERROR
        {
            return 0 != 0;
        }
    }
    return 1 != 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_hash_table_count")]
pub unsafe extern "C-unwind" fn av1_hash_table_count(
    p_hash_table: *const hash_table,
    hash_value: u32,
) -> i32 {
    if (*((*p_hash_table).p_lookup_table).offset(hash_value as isize)).is_null() {
        return 0;
    } else {
        return (**((*p_hash_table).p_lookup_table).offset(hash_value as isize)).size as i32;
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_hash_get_first_iterator"
)]
pub unsafe extern "C-unwind" fn av1_hash_get_first_iterator(
    p_hash_table: *mut hash_table,
    hash_value: u32,
) -> VectorIterator {
    if cfg!(debug_assertions) as i32 != 0 && !(av1_hash_table_count(p_hash_table, hash_value) > 0) {
        crate::platform::ferrisma_assert_fail(
            b"av1_hash_table_count(p_hash_table, hash_value) > 0\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/hash_motion.c\0" as *const u8 as *const core::ffi::c_char,
            165 as u32,
            (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                *b"av1_hash_get_first_iterator\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return aom_vector_begin(*((*p_hash_table).p_lookup_table).offset(hash_value as isize));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_generate_block_2x2_hash_value"
)]
pub unsafe extern "C-unwind" fn av1_generate_block_2x2_hash_value(
    picture: *const YV12_BUFFER_CONFIG,
    pic_block_hash: *mut u32,
) {
    let width: i32 = 2;
    let height: i32 = 2;
    let x_end: i32 = (*picture).c2rust_unnamed_1.c2rust_unnamed.y_crop_width - width + 1;
    let y_end: i32 = (*picture).c2rust_unnamed_2.c2rust_unnamed.y_crop_height - height + 1;
    if (*picture).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        let mut p: [u16; 4] = [0; 4];
        let mut pos: i32 = 0;
        let mut y_pos: i32 = 0;
        while y_pos < y_end {
            let mut x_pos: i32 = 0;
            while x_pos < x_end {
                get_pixels_in_1D_short_array_by_block_2x2(
                    ((((*picture).c2rust_unnamed_4.c2rust_unnamed.y_buffer as usize) << 1)
                        as *mut u16)
                        .offset(
                            (y_pos * (*picture).c2rust_unnamed_3.c2rust_unnamed.y_stride) as isize,
                        )
                        .offset(x_pos as isize),
                    (*picture).c2rust_unnamed_3.c2rust_unnamed.y_stride,
                    p.as_mut_ptr(),
                );
                *pic_block_hash.offset(pos as isize) =
                    get_xor_hash_value_hbd(p[0], p[1], p[2], p[3]);
                pos += 1;
                x_pos += 1;
            }
            pos += width - 1;
            y_pos += 1;
        }
    } else {
        let mut p_0: [u8; 4] = [0; 4];
        let mut pos_0: i32 = 0;
        let mut y_pos_0: i32 = 0;
        while y_pos_0 < y_end {
            let mut x_pos_0: i32 = 0;
            while x_pos_0 < x_end {
                get_pixels_in_1D_char_array_by_block_2x2(
                    ((*picture).c2rust_unnamed_4.c2rust_unnamed.y_buffer)
                        .offset(
                            (y_pos_0 * (*picture).c2rust_unnamed_3.c2rust_unnamed.y_stride)
                                as isize,
                        )
                        .offset(x_pos_0 as isize),
                    (*picture).c2rust_unnamed_3.c2rust_unnamed.y_stride,
                    p_0.as_mut_ptr(),
                );
                *pic_block_hash.offset(pos_0 as isize) =
                    get_identity_hash_value(p_0[0], p_0[1], p_0[2], p_0[3]);
                pos_0 += 1;
                x_pos_0 += 1;
            }
            pos_0 += width - 1;
            y_pos_0 += 1;
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_generate_block_hash_value"
)]
pub unsafe extern "C-unwind" fn av1_generate_block_hash_value(
    intrabc_hash_info: *mut IntraBCHashInfo,
    picture: *const YV12_BUFFER_CONFIG,
    block_size: i32,
    src_pic_block_hash: *const u32,
    dst_pic_block_hash: *mut u32,
) {
    let calc: *mut CRC32C = &raw mut (*intrabc_hash_info).crc_calculator;
    let pic_width: i32 = (*picture).c2rust_unnamed_1.c2rust_unnamed.y_crop_width;
    let x_end: i32 = (*picture).c2rust_unnamed_1.c2rust_unnamed.y_crop_width - block_size + 1;
    let y_end: i32 = (*picture).c2rust_unnamed_2.c2rust_unnamed.y_crop_height - block_size + 1;
    let src_size: i32 = block_size >> 1;
    let mut p: [u32; 4] = [0; 4];
    let length: i32 = ::core::mem::size_of::<[u32; 4]>() as i32;
    let mut pos: i32 = 0;
    let mut y_pos: i32 = 0;
    while y_pos < y_end {
        let mut x_pos: i32 = 0;
        while x_pos < x_end {
            p[0] = *src_pic_block_hash.offset(pos as isize);
            p[1] = *src_pic_block_hash.offset((pos + src_size) as isize);
            p[2] = *src_pic_block_hash.offset((pos + src_size * pic_width) as isize);
            p[3] = *src_pic_block_hash.offset((pos + src_size * pic_width + src_size) as isize);
            *dst_pic_block_hash.offset(pos as isize) = av1_get_crc32c_value_c(
                calc as *mut core::ffi::c_void,
                p.as_mut_ptr() as *mut u8,
                length as usize,
            );
            pos += 1;
            x_pos += 1;
        }
        pos += block_size - 1;
        y_pos += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_add_to_hash_map_by_row_with_precal_data"
)]
pub unsafe extern "C-unwind" fn av1_add_to_hash_map_by_row_with_precal_data(
    p_hash_table: *mut hash_table,
    pic_hash: *const u32,
    pic_width: i32,
    pic_height: i32,
    block_size: i32,
) -> bool {
    let x_end: i32 = pic_width - block_size + 1;
    let y_end: i32 = pic_height - block_size + 1;
    let mut add_value: i32 = hash_block_size_to_index(block_size);
    if cfg!(debug_assertions) as i32 != 0 && !(add_value >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"add_value >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/hash_motion.c\0" as *const u8 as *const core::ffi::c_char,
            257 as u32,
            (::core::mem::transmute::<[u8; 44], [core::ffi::c_char; 44]>(
                *b"av1_add_to_hash_map_by_row_with_precal_data\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    add_value <<= kSrcBits;
    let crc_mask: i32 = (1 << kSrcBits) - 1;
    let mut step: i32 = block_size;
    let mut x_offset: i32 = 0;
    let mut y_offset: i32 = 0;
    while step > 1 {
        let mut x_pos: i32 = x_offset;
        while x_pos < x_end {
            let mut y_pos: i32 = y_offset;
            while y_pos < y_end {
                let pos: i32 = y_pos * pic_width + x_pos;
                let mut curr_block_hash: block_hash = _block_hash {
                    x: 0,
                    y: 0,
                    hash_value2: 0,
                };
                curr_block_hash.x = x_pos as i16;
                curr_block_hash.y = y_pos as i16;
                let hash_value1: u32 = (*pic_hash.offset(pos as isize) & crc_mask as u32)
                    .wrapping_add(add_value as u32);
                curr_block_hash.hash_value2 = *pic_hash.offset(pos as isize);
                if !hash_table_add_to_table(p_hash_table, hash_value1, &raw mut curr_block_hash) {
                    return 0 != 0;
                }
                y_pos += step;
            }
            x_pos += step;
        }
        if x_offset == 0 && y_offset == 0 {
            x_offset = step / 2;
        } else if x_offset == step / 2 && y_offset == 0 {
            x_offset = 0;
            y_offset = step / 2;
        } else if x_offset == 0 && y_offset == step / 2 {
            x_offset = step / 2;
        } else {
            if cfg!(debug_assertions) as i32 != 0 && !(x_offset == step / 2 && y_offset == step / 2)
            {
                crate::platform::ferrisma_assert_fail(
                    b"x_offset == step / 2 && y_offset == step / 2\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/hash_motion.c\0" as *const u8
                        as *const core::ffi::c_char,
                    331 as u32,
                    (::core::mem::transmute::<[u8; 44], [core::ffi::c_char; 44]>(
                        *b"av1_add_to_hash_map_by_row_with_precal_data\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            step /= 2;
            x_offset = step / 2;
            y_offset = 0;
        }
    }
    return 1 != 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_hash_is_horizontal_perfect"
)]
pub unsafe extern "C-unwind" fn av1_hash_is_horizontal_perfect(
    picture: *const YV12_BUFFER_CONFIG,
    block_size: i32,
    x_start: i32,
    y_start: i32,
) -> i32 {
    let stride: i32 = (*picture).c2rust_unnamed_3.c2rust_unnamed.y_stride;
    let mut p: *const u8 = ((*picture).c2rust_unnamed_4.c2rust_unnamed.y_buffer)
        .offset((y_start * stride) as isize)
        .offset(x_start as isize);
    if (*picture).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        let mut p16: *const u16 = ((p as usize) << 1) as *mut u16;
        let mut i: i32 = 0;
        while i < block_size {
            let mut j: i32 = 1;
            while j < block_size {
                if *p16.offset(j as isize) as i32 != *p16.offset(0) as i32 {
                    return 0;
                }
                j += 1;
            }
            p16 = p16.offset(stride as isize);
            i += 1;
        }
    } else {
        let mut i_0: i32 = 0;
        while i_0 < block_size {
            let mut j_0: i32 = 1;
            while j_0 < block_size {
                if *p.offset(j_0 as isize) as i32 != *p.offset(0) as i32 {
                    return 0;
                }
                j_0 += 1;
            }
            p = p.offset(stride as isize);
            i_0 += 1;
        }
    }
    return 1;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_hash_is_vertical_perfect"
)]
pub unsafe extern "C-unwind" fn av1_hash_is_vertical_perfect(
    picture: *const YV12_BUFFER_CONFIG,
    block_size: i32,
    x_start: i32,
    y_start: i32,
) -> i32 {
    let stride: i32 = (*picture).c2rust_unnamed_3.c2rust_unnamed.y_stride;
    let p: *const u8 = ((*picture).c2rust_unnamed_4.c2rust_unnamed.y_buffer)
        .offset((y_start * stride) as isize)
        .offset(x_start as isize);
    if (*picture).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        let p16: *const u16 = ((p as usize) << 1) as *mut u16;
        let mut i: i32 = 0;
        while i < block_size {
            let mut j: i32 = 1;
            while j < block_size {
                if *p16.offset((j * stride + i) as isize) as i32 != *p16.offset(i as isize) as i32 {
                    return 0;
                }
                j += 1;
            }
            i += 1;
        }
    } else {
        let mut i_0: i32 = 0;
        while i_0 < block_size {
            let mut j_0: i32 = 1;
            while j_0 < block_size {
                if *p.offset((j_0 * stride + i_0) as isize) as i32 != *p.offset(i_0 as isize) as i32
                {
                    return 0;
                }
                j_0 += 1;
            }
            i_0 += 1;
        }
    }
    return 1;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_block_hash_value"
)]
pub unsafe extern "C-unwind" fn av1_get_block_hash_value(
    intra_bc_hash_info: *mut IntraBCHashInfo,
    y_src: *const u8,
    stride: i32,
    block_size: i32,
    hash_value1: *mut u32,
    hash_value2: *mut u32,
    use_highbitdepth: i32,
) {
    let mut add_value: i32 = hash_block_size_to_index(block_size);
    if cfg!(debug_assertions) as i32 != 0 && !(add_value >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"add_value >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/hash_motion.c\0" as *const u8 as *const core::ffi::c_char,
            403 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_get_block_hash_value\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    add_value <<= kSrcBits;
    let crc_mask: i32 = (1 << kSrcBits) - 1;
    let calc: *mut CRC32C = &raw mut (*intra_bc_hash_info).crc_calculator;
    let buf: *mut *mut u32 = ((*intra_bc_hash_info).hash_value_buffer).as_mut_ptr();
    let mut sub_block_in_width: i32 = block_size >> 1;
    if use_highbitdepth != 0 {
        let mut pixel_to_hash: [u16; 4] = [0; 4];
        let y16_src: *mut u16 = ((y_src as usize) << 1) as *mut u16;
        let mut y_pos: i32 = 0;
        while y_pos < block_size {
            let mut x_pos: i32 = 0;
            while x_pos < block_size {
                let pos: i32 = (y_pos >> 1) * sub_block_in_width + (x_pos >> 1);
                get_pixels_in_1D_short_array_by_block_2x2(
                    y16_src
                        .offset((y_pos * stride) as isize)
                        .offset(x_pos as isize),
                    stride,
                    pixel_to_hash.as_mut_ptr(),
                );
                if cfg!(debug_assertions) as i32 != 0 && !(pos < 4096) {
                    crate::platform::ferrisma_assert_fail(
                        b"pos < AOM_BUFFER_SIZE_FOR_BLOCK_HASH\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/hash_motion.c\0" as *const u8
                            as *const core::ffi::c_char,
                        420 as u32,
                        (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                            *b"av1_get_block_hash_value\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                *(*buf.offset(0)).offset(pos as isize) = get_xor_hash_value_hbd(
                    pixel_to_hash[0],
                    pixel_to_hash[1],
                    pixel_to_hash[2],
                    pixel_to_hash[3],
                );
                x_pos += 2;
            }
            y_pos += 2;
        }
    } else {
        let mut pixel_to_hash_0: [u8; 4] = [0; 4];
        let mut y_pos_0: i32 = 0;
        while y_pos_0 < block_size {
            let mut x_pos_0: i32 = 0;
            while x_pos_0 < block_size {
                let pos_0: i32 = (y_pos_0 >> 1) * sub_block_in_width + (x_pos_0 >> 1);
                get_pixels_in_1D_char_array_by_block_2x2(
                    y_src
                        .offset((y_pos_0 * stride) as isize)
                        .offset(x_pos_0 as isize),
                    stride,
                    pixel_to_hash_0.as_mut_ptr(),
                );
                if cfg!(debug_assertions) as i32 != 0 && !(pos_0 < 4096) {
                    crate::platform::ferrisma_assert_fail(
                        b"pos < AOM_BUFFER_SIZE_FOR_BLOCK_HASH\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/hash_motion.c\0" as *const u8
                            as *const core::ffi::c_char,
                        436 as u32,
                        (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                            *b"av1_get_block_hash_value\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                *(*buf.offset(0)).offset(pos_0 as isize) = get_identity_hash_value(
                    pixel_to_hash_0[0],
                    pixel_to_hash_0[1],
                    pixel_to_hash_0[2],
                    pixel_to_hash_0[3],
                );
                x_pos_0 += 2;
            }
            y_pos_0 += 2;
        }
    }
    let mut src_sub_block_in_width: i32 = sub_block_in_width;
    sub_block_in_width >>= 1;
    let mut src_idx: i32 = 0;
    let mut dst_idx: i32 = (src_idx == 0) as i32;
    let mut to_hash: [u32; 4] = [0; 4];
    let mut sub_width: i32 = 4;
    while sub_width <= block_size {
        dst_idx = (src_idx == 0) as i32;
        let mut dst_pos: i32 = 0;
        let mut y_pos_1: i32 = 0;
        while y_pos_1 < sub_block_in_width {
            let mut x_pos_1: i32 = 0;
            while x_pos_1 < sub_block_in_width {
                let srcPos: i32 = (y_pos_1 << 1) * src_sub_block_in_width + (x_pos_1 << 1);
                if cfg!(debug_assertions) as i32 != 0 && !((srcPos + 1) < 4096) {
                    crate::platform::ferrisma_assert_fail(
                        b"srcPos + 1 < AOM_BUFFER_SIZE_FOR_BLOCK_HASH\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/hash_motion.c\0" as *const u8
                            as *const core::ffi::c_char,
                        465 as u32,
                        (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                            *b"av1_get_block_hash_value\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                if cfg!(debug_assertions) as i32 != 0
                    && !((srcPos + src_sub_block_in_width + 1) < 4096)
                {
                    crate::platform::ferrisma_assert_fail(
                        b"srcPos + src_sub_block_in_width + 1 < AOM_BUFFER_SIZE_FOR_BLOCK_HASH\0"
                            as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/hash_motion.c\0" as *const u8
                            as *const core::ffi::c_char,
                        467 as u32,
                        (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                            *b"av1_get_block_hash_value\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                if cfg!(debug_assertions) as i32 != 0 && !(dst_pos < 4096) {
                    crate::platform::ferrisma_assert_fail(
                        b"dst_pos < AOM_BUFFER_SIZE_FOR_BLOCK_HASH\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/hash_motion.c\0" as *const u8
                            as *const core::ffi::c_char,
                        468 as u32,
                        (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                            *b"av1_get_block_hash_value\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                to_hash[0] = *(*buf.offset(src_idx as isize)).offset(srcPos as isize);
                to_hash[1] = *(*buf.offset(src_idx as isize)).offset((srcPos + 1) as isize);
                to_hash[2] = *(*buf.offset(src_idx as isize))
                    .offset((srcPos + src_sub_block_in_width) as isize);
                to_hash[3] = *(*buf.offset(src_idx as isize))
                    .offset((srcPos + src_sub_block_in_width + 1) as isize);
                *(*buf.offset(dst_idx as isize)).offset(dst_pos as isize) = av1_get_crc32c_value_c(
                    calc as *mut core::ffi::c_void,
                    to_hash.as_mut_ptr() as *mut u8,
                    ::core::mem::size_of::<[u32; 4]>() as usize,
                );
                dst_pos += 1;
                x_pos_1 += 1;
            }
            y_pos_1 += 1;
        }
        src_sub_block_in_width = sub_block_in_width;
        sub_block_in_width >>= 1;
        sub_width *= 2;
        src_idx = (src_idx == 0) as i32;
    }
    *hash_value1 = (*(*buf.offset(dst_idx as isize)).offset(0) & crc_mask as u32)
        .wrapping_add(add_value as u32);
    *hash_value2 = *(*buf.offset(dst_idx as isize)).offset(0);
}
