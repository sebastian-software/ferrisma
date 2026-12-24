/*
 * Copyright (c) 2017, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/decoder/obu.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom::aom_image::{
    aom_img_metadata_alloc, aom_img_metadata_array_alloc, aom_img_metadata_free,
};
use crate::aom::aom_integer::aom_uleb_decode;
use crate::aom_dsp::bitreader_buffer::{aom_rb_bytes_read, aom_rb_read_bit, aom_rb_read_literal};
use crate::aom_scale::generic::yv12config::aom_alloc_frame_buffer;
use crate::aom_scale::generic::yv12extend::{
    aom_yv12_partial_copy_u_c, aom_yv12_partial_copy_v_c, aom_yv12_partial_copy_y_c,
};
use crate::av1::common::obu_util::aom_read_obu_header_and_size;
use crate::av1::common::tile_common::av1_get_uniform_tile_size;
use crate::av1::common::timing::av1_max_level_bitrate;
use crate::av1::decoder::decodeframe::{
    av1_check_trailing_bits, av1_decode_frame_headers_and_setup, av1_decode_tg_tiles_and_wrapup,
    av1_init_read_bit_buffer, av1_read_color_config, av1_read_decoder_model_info,
    av1_read_op_parameters_info, av1_read_profile, av1_read_sequence_header,
    av1_read_timing_info_header, av1_set_single_tile_decoding_mode,
};
use crate::av1::decoder::decoder::av1_set_reference_dec;
use crate::av1::decoder::types::*;
use crate::types::*;
use libc::{memcmp, memset, realloc};

pub const CONFIG_MAX_DECODE_PROFILE: i32 = 2;
pub const CONFIG_NORMAL_TILE_MODE: i32 = 0;
#[inline]
unsafe extern "C-unwind" fn av1_num_planes(cm: *const AV1_COMMON) -> i32 {
    return if (*(*cm).seq_params).monochrome as i32 != 0 {
        1
    } else {
        MAX_MB_PLANE
    };
}
#[inline]
extern "C-unwind" fn is_valid_seq_level_idx(seq_level_idx: AV1_LEVEL) -> i32 {
    return (seq_level_idx as i32 == SEQ_LEVEL_MAX as i32
        || (seq_level_idx as i32) < SEQ_LEVELS as i32
            && seq_level_idx as i32 != SEQ_LEVEL_2_2 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_2_3 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_3_2 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_3_3 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_4_2 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_4_3 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_7_0 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_7_1 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_7_2 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_7_3 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_8_0 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_8_1 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_8_2 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_8_3 as i32) as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_get_num_layers_from_operating_point_idc"
)]
pub unsafe extern "C-unwind" fn aom_get_num_layers_from_operating_point_idc(
    operating_point_idc: i32,
    number_spatial_layers: *mut u32,
    number_temporal_layers: *mut u32,
) -> aom_codec_err_t {
    if number_spatial_layers.is_null() || number_temporal_layers.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    if operating_point_idc == 0 {
        *number_temporal_layers = 1 as u32;
        *number_spatial_layers = 1 as u32;
    } else {
        *number_spatial_layers = 0 as u32;
        *number_temporal_layers = 0 as u32;
        let mut j: i32 = 0;
        while j < MAX_NUM_SPATIAL_LAYERS {
            *number_spatial_layers = (*number_spatial_layers)
                .wrapping_add((operating_point_idc >> j + MAX_NUM_TEMPORAL_LAYERS & 0x1) as u32);
            j += 1;
        }
        let mut j_0: i32 = 0;
        while j_0 < MAX_NUM_TEMPORAL_LAYERS {
            *number_temporal_layers =
                (*number_temporal_layers).wrapping_add((operating_point_idc >> j_0 & 0x1) as u32);
            j_0 += 1;
        }
    }
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn is_obu_in_current_operating_point(
    pbi: *mut AV1Decoder,
    obu_header: *const ObuHeader,
) -> i32 {
    if (*pbi).current_operating_point == 0 || (*obu_header).has_extension == 0 {
        return 1;
    }
    if (*pbi).current_operating_point >> (*obu_header).temporal_layer_id & 0x1 != 0
        && (*pbi).current_operating_point >> (*obu_header).spatial_layer_id + 8 & 0x1 != 0
    {
        return 1;
    }
    return 0;
}
unsafe extern "C-unwind" fn byte_alignment(
    error_info: *mut aom_internal_error_info,
    rb: *mut aom_read_bit_buffer,
) {
    while (*rb).bit_offset & 7 as u32 != 0 {
        if aom_rb_read_bit(rb) != 0 {
            aom_internal_error(
                error_info,
                AOM_CODEC_CORRUPT_FRAME,
                b"byte_alignment() is not all 0 bits\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
}
extern "C-unwind" fn read_temporal_delimiter_obu() -> u32 {
    return 0 as u32;
}
unsafe extern "C-unwind" fn read_bitstream_level(
    seq_level_idx: *mut AV1_LEVEL,
    rb: *mut aom_read_bit_buffer,
) -> i32 {
    *seq_level_idx = aom_rb_read_literal(rb, LEVEL_BITS) as AV1_LEVEL;
    if is_valid_seq_level_idx(*seq_level_idx) == 0 {
        return 0;
    }
    return 1;
}
unsafe extern "C-unwind" fn are_seq_headers_consistent(
    seq_params_old: *const SequenceHeader,
    seq_params_new: *const SequenceHeader,
) -> i32 {
    return (memcmp(
        seq_params_old as *const core::ffi::c_void,
        seq_params_new as *const core::ffi::c_void,
        360 as usize,
    ) == 0) as i32;
}
unsafe extern "C-unwind" fn read_sequence_header_obu(
    pbi: *mut AV1Decoder,
    rb: *mut aom_read_bit_buffer,
) -> u32 {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let saved_bit_offset: u32 = (*rb).bit_offset;
    if cfg!(debug_assertions) as i32 != 0 && ((*rb).error_handler).is_none() {
        crate::platform::ferrisma_assert_fail(
            b"rb->error_handler\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/obu.c\0" as *const u8 as *const core::ffi::c_char,
            110 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"read_sequence_header_obu\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut sh: SequenceHeader = *(*cm).seq_params;
    let seq_params: *mut SequenceHeader = &raw mut sh;
    (*seq_params).profile = av1_read_profile(rb);
    if (*seq_params).profile as i32 > CONFIG_MAX_DECODE_PROFILE {
        (*pbi).error.error_code = AOM_CODEC_UNSUP_BITSTREAM;
        return 0 as u32;
    }
    (*seq_params).still_picture = aom_rb_read_bit(rb) as u8;
    (*seq_params).reduced_still_picture_hdr = aom_rb_read_bit(rb) as u8;
    if (*seq_params).still_picture == 0 && (*seq_params).reduced_still_picture_hdr as i32 != 0 {
        (*pbi).error.error_code = AOM_CODEC_UNSUP_BITSTREAM;
        return 0 as u32;
    }
    if (*seq_params).reduced_still_picture_hdr != 0 {
        (*seq_params).timing_info_present = 0;
        (*seq_params).decoder_model_info_present_flag = 0 as u8;
        (*seq_params).display_model_info_present_flag = 0 as u8;
        (*seq_params).operating_points_cnt_minus_1 = 0;
        (*seq_params).operating_point_idc[0] = 0;
        (*seq_params).has_nonzero_operating_point_idc = 0 != 0;
        if read_bitstream_level(
            &raw mut *((*seq_params).seq_level_idx).as_mut_ptr().offset(0),
            rb,
        ) == 0
        {
            aom_internal_error(
                &raw mut (*pbi).error as *mut aom_internal_error_info,
                AOM_CODEC_UNSUP_BITSTREAM,
                b"Value %d of seq_level_idx[%d] is not yet defined\0" as *const u8
                    as *const core::ffi::c_char,
                (*seq_params).seq_level_idx[0] as i32,
                0,
            );
        }
        (*seq_params).tier[0] = 0 as u8;
        (*seq_params).op_params[0].decoder_model_param_present_flag = 0;
        (*seq_params).op_params[0].display_model_param_present_flag = 0;
    } else {
        (*seq_params).timing_info_present = aom_rb_read_bit(rb);
        if (*seq_params).timing_info_present != 0 {
            av1_read_timing_info_header(
                &raw mut (*seq_params).timing_info,
                &raw mut (*pbi).error,
                rb,
            );
            (*seq_params).decoder_model_info_present_flag = aom_rb_read_bit(rb) as u8;
            if (*seq_params).decoder_model_info_present_flag != 0 {
                av1_read_decoder_model_info(&raw mut (*seq_params).decoder_model_info, rb);
            }
        } else {
            (*seq_params).decoder_model_info_present_flag = 0 as u8;
        }
        (*seq_params).display_model_info_present_flag = aom_rb_read_bit(rb) as u8;
        (*seq_params).operating_points_cnt_minus_1 =
            aom_rb_read_literal(rb, OP_POINTS_CNT_MINUS_1_BITS);
        (*seq_params).has_nonzero_operating_point_idc = 0 != 0;
        let mut i: i32 = 0;
        while i < (*seq_params).operating_points_cnt_minus_1 + 1 {
            (*seq_params).operating_point_idc[i as usize] =
                aom_rb_read_literal(rb, OP_POINTS_IDC_BITS);
            if (*seq_params).operating_point_idc[i as usize] != 0 {
                (*seq_params).has_nonzero_operating_point_idc = 1 != 0;
            }
            if read_bitstream_level(
                &raw mut *((*seq_params).seq_level_idx)
                    .as_mut_ptr()
                    .offset(i as isize),
                rb,
            ) == 0
            {
                aom_internal_error(
                    &raw mut (*pbi).error as *mut aom_internal_error_info,
                    AOM_CODEC_UNSUP_BITSTREAM,
                    b"Value %d of seq_level_idx[%d] is not yet defined\0" as *const u8
                        as *const core::ffi::c_char,
                    (*seq_params).seq_level_idx[i as usize] as i32,
                    i,
                );
            }
            if (*seq_params).seq_level_idx[i as usize] as i32 >= SEQ_LEVEL_4_0 as i32 {
                (*seq_params).tier[i as usize] = aom_rb_read_bit(rb) as u8;
            } else {
                (*seq_params).tier[i as usize] = 0 as u8;
            }
            if (*seq_params).decoder_model_info_present_flag != 0 {
                (*seq_params).op_params[i as usize].decoder_model_param_present_flag =
                    aom_rb_read_bit(rb);
                if (*seq_params).op_params[i as usize].decoder_model_param_present_flag != 0 {
                    av1_read_op_parameters_info(
                        &raw mut *((*seq_params).op_params).as_mut_ptr().offset(i as isize),
                        (*seq_params)
                            .decoder_model_info
                            .encoder_decoder_buffer_delay_length,
                        rb,
                    );
                }
            } else {
                (*seq_params).op_params[i as usize].decoder_model_param_present_flag = 0;
            }
            if (*seq_params).timing_info_present != 0
                && ((*seq_params).timing_info.equal_picture_interval != 0
                    || (*seq_params).op_params[i as usize].decoder_model_param_present_flag != 0)
            {
                (*seq_params).op_params[i as usize].bitrate = av1_max_level_bitrate(
                    (*seq_params).profile,
                    (*seq_params).seq_level_idx[i as usize] as i32,
                    (*seq_params).tier[i as usize] as i32,
                );
                if (*seq_params).op_params[i as usize].bitrate == 0 as i64 {
                    aom_internal_error(
                        &raw mut (*pbi).error as *mut aom_internal_error_info,
                        AOM_CODEC_UNSUP_BITSTREAM,
                        b"AV1 does not support this combination of profile, level, and tier.\0"
                            as *const u8 as *const core::ffi::c_char,
                    );
                }
                (*seq_params).op_params[i as usize].buffer_size =
                    (*seq_params).op_params[i as usize].bitrate;
            }
            if (*seq_params).timing_info_present != 0
                && (*seq_params).timing_info.equal_picture_interval != 0
                && (*seq_params).op_params[i as usize].decoder_model_param_present_flag == 0
            {
                (*seq_params).op_params[i as usize].decoder_buffer_delay = 70000 as u32;
                (*seq_params).op_params[i as usize].encoder_buffer_delay = 20000 as u32;
                (*seq_params).op_params[i as usize].low_delay_mode_flag = 0;
            }
            if (*seq_params).display_model_info_present_flag != 0 {
                (*seq_params).op_params[i as usize].display_model_param_present_flag =
                    aom_rb_read_bit(rb);
                if (*seq_params).op_params[i as usize].display_model_param_present_flag != 0 {
                    (*seq_params).op_params[i as usize].initial_display_delay =
                        aom_rb_read_literal(rb, 4) + 1;
                    if (*seq_params).op_params[i as usize].initial_display_delay > 10 {
                        aom_internal_error(
                            &raw mut (*pbi).error as *mut aom_internal_error_info,
                            AOM_CODEC_UNSUP_BITSTREAM,
                            b"AV1 does not support more than 10 decoded frames delay\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    }
                } else {
                    (*seq_params).op_params[i as usize].initial_display_delay = 10;
                }
            } else {
                (*seq_params).op_params[i as usize].display_model_param_present_flag = 0;
                (*seq_params).op_params[i as usize].initial_display_delay = 10;
            }
            i += 1;
        }
    }
    let mut operating_point: i32 = (*pbi).operating_point;
    if operating_point < 0 || operating_point > (*seq_params).operating_points_cnt_minus_1 {
        operating_point = 0;
    }
    (*pbi).current_operating_point = (*seq_params).operating_point_idc[operating_point as usize];
    let status: aom_codec_err_t = aom_get_num_layers_from_operating_point_idc(
        (*pbi).current_operating_point,
        &raw mut (*pbi).number_spatial_layers,
        &raw mut (*pbi).number_temporal_layers,
    );
    if status as u32 != AOM_CODEC_OK as i32 as u32 {
        (*pbi).error.error_code = status;
        return 0 as u32;
    }
    av1_read_sequence_header(cm, rb, seq_params);
    av1_read_color_config(
        rb,
        (*pbi).allow_lowbitdepth,
        seq_params,
        &raw mut (*pbi).error,
    );
    if !((*seq_params).subsampling_x == 0 && (*seq_params).subsampling_y == 0)
        && !((*seq_params).subsampling_x == 1 && (*seq_params).subsampling_y == 1)
        && !((*seq_params).subsampling_x == 1 && (*seq_params).subsampling_y == 0)
    {
        aom_internal_error(
            &raw mut (*pbi).error as *mut aom_internal_error_info,
            AOM_CODEC_UNSUP_BITSTREAM,
            b"Only 4:4:4, 4:2:2 and 4:2:0 are currently supported, %d %d subsampling is not supported.\n\0"
                as *const u8 as *const core::ffi::c_char,
            (*seq_params).subsampling_x,
            (*seq_params).subsampling_y,
        );
    }
    (*seq_params).film_grain_params_present = aom_rb_read_bit(rb) as u8;
    if av1_check_trailing_bits(pbi as *mut AV1Decoder, rb) != 0 {
        return 0 as u32;
    }
    if (*pbi).sequence_header_ready != 0 {
        if are_seq_headers_consistent((*cm).seq_params, seq_params) == 0 {
            (*pbi).sequence_header_changed = 1;
        }
    }
    *(*cm).seq_params = *seq_params;
    (*pbi).sequence_header_ready = 1;
    return ((*rb).bit_offset)
        .wrapping_sub(saved_bit_offset)
        .wrapping_add(7 as u32)
        >> 3;
}
unsafe extern "C-unwind" fn read_frame_header_obu(
    pbi: *mut AV1Decoder,
    rb: *mut aom_read_bit_buffer,
    data: *const u8,
    p_data_end: *mut *const u8,
    trailing_bits_present: i32,
) -> u32 {
    let hdr_size: u32 =
        av1_decode_frame_headers_and_setup(pbi as *mut AV1Decoder, rb, trailing_bits_present)
            as u32;
    let cm: *const AV1_COMMON = &raw mut (*pbi).common;
    if (*cm).show_existing_frame != 0 {
        *p_data_end = data.offset(hdr_size as isize);
    }
    return hdr_size;
}
unsafe extern "C-unwind" fn read_tile_group_header(
    pbi: *mut AV1Decoder,
    rb: *mut aom_read_bit_buffer,
    start_tile: *mut i32,
    end_tile: *mut i32,
    tile_start_implicit: i32,
) -> u32 {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let tiles: *mut CommonTileParams = &raw mut (*cm).tiles;
    let saved_bit_offset: u32 = (*rb).bit_offset;
    let mut tile_start_and_end_present_flag: i32 = 0;
    let num_tiles: i32 = (*tiles).rows * (*tiles).cols;
    if (*tiles).large_scale == 0 && num_tiles > 1 {
        tile_start_and_end_present_flag = aom_rb_read_bit(rb);
        if tile_start_implicit != 0 && tile_start_and_end_present_flag != 0 {
            aom_internal_error(
                &raw mut (*pbi).error as *mut aom_internal_error_info,
                AOM_CODEC_UNSUP_BITSTREAM,
                b"For OBU_FRAME type obu tile_start_and_end_present_flag must be 0\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    if (*tiles).large_scale != 0 || num_tiles == 1 || tile_start_and_end_present_flag == 0 {
        *start_tile = 0;
        *end_tile = num_tiles - 1;
    } else {
        let tile_bits: i32 = (*tiles).log2_rows + (*tiles).log2_cols;
        *start_tile = aom_rb_read_literal(rb, tile_bits);
        *end_tile = aom_rb_read_literal(rb, tile_bits);
    }
    if *start_tile != (*pbi).next_start_tile {
        aom_internal_error(
            &raw mut (*pbi).error as *mut aom_internal_error_info,
            AOM_CODEC_CORRUPT_FRAME,
            b"tg_start (%d) must be equal to %d\0" as *const u8 as *const core::ffi::c_char,
            *start_tile,
            (*pbi).next_start_tile,
        );
    }
    if *start_tile > *end_tile {
        aom_internal_error(
            &raw mut (*pbi).error as *mut aom_internal_error_info,
            AOM_CODEC_CORRUPT_FRAME,
            b"tg_end (%d) must be greater than or equal to tg_start (%d)\0" as *const u8
                as *const core::ffi::c_char,
            *end_tile,
            *start_tile,
        );
    }
    if *end_tile >= num_tiles {
        aom_internal_error(
            &raw mut (*pbi).error as *mut aom_internal_error_info,
            AOM_CODEC_CORRUPT_FRAME,
            b"tg_end (%d) must be less than NumTiles (%d)\0" as *const u8
                as *const core::ffi::c_char,
            *end_tile,
            num_tiles,
        );
    }
    (*pbi).next_start_tile = if *end_tile == num_tiles - 1 {
        0
    } else {
        *end_tile + 1
    };
    return ((*rb).bit_offset)
        .wrapping_sub(saved_bit_offset)
        .wrapping_add(7 as u32)
        >> 3;
}
unsafe extern "C-unwind" fn read_one_tile_group_obu(
    pbi: *mut AV1Decoder,
    rb: *mut aom_read_bit_buffer,
    is_first_tg: i32,
    mut data: *const u8,
    data_end: *const u8,
    p_data_end: *mut *const u8,
    is_last_tg: *mut i32,
    tile_start_implicit: i32,
) -> u32 {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let mut start_tile: i32 = 0;
    let mut end_tile: i32 = 0;
    if cfg!(debug_assertions) as i32 != 0 && !((*rb).bit_offset & 7 as u32 == 0 as u32) {
        crate::platform::ferrisma_assert_fail(
            b"(rb->bit_offset & 7) == 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/obu.c\0" as *const u8 as *const core::ffi::c_char,
            357 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"read_one_tile_group_obu\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(((*rb).bit_buffer).offset(aom_rb_bytes_read(rb) as isize) == data)
    {
        crate::platform::ferrisma_assert_fail(
            b"rb->bit_buffer + aom_rb_bytes_read(rb) == data\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/obu.c\0" as *const u8 as *const core::ffi::c_char,
            358 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"read_one_tile_group_obu\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let header_size: u32 = read_tile_group_header(
        pbi,
        rb,
        &raw mut start_tile,
        &raw mut end_tile,
        tile_start_implicit,
    );
    byte_alignment(&raw mut (*pbi).error, rb);
    data = data.offset(header_size as isize);
    av1_decode_tg_tiles_and_wrapup(
        pbi as *mut AV1Decoder,
        data,
        data_end,
        p_data_end,
        start_tile,
        end_tile,
        is_first_tg,
    );
    let tg_payload_size: u32 = (*p_data_end).offset_from(data) as isize as u32;
    *is_last_tg = (end_tile == (*cm).tiles.rows * (*cm).tiles.cols - 1) as i32;
    return header_size.wrapping_add(tg_payload_size);
}
unsafe extern "C-unwind" fn alloc_tile_list_buffer(
    pbi: *mut AV1Decoder,
    tile_width_in_pixels: i32,
    tile_height_in_pixels: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let output_frame_width: i32 =
        ((*pbi).output_frame_width_in_tiles_minus_1 + 1) * tile_width_in_pixels;
    let output_frame_height: i32 =
        ((*pbi).output_frame_height_in_tiles_minus_1 + 1) * tile_height_in_pixels;
    if cfg!(debug_assertions) as i32 != 0
        && !((*pbi).tile_count_minus_1 + 1
            <= ((*pbi).output_frame_width_in_tiles_minus_1 + 1)
                * ((*pbi).output_frame_height_in_tiles_minus_1 + 1))
    {
        crate::platform::ferrisma_assert_fail(
            b"(pbi->tile_count_minus_1 + 1) <= (pbi->output_frame_width_in_tiles_minus_1 + 1) * (pbi->output_frame_height_in_tiles_minus_1 + 1)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/obu.c\0" as *const u8 as *const core::ffi::c_char,
            388 as u32,
            (::core::mem::transmute::<
                [u8; 23],
                [core::ffi::c_char; 23],
            >(*b"alloc_tile_list_buffer\0"))
                .as_ptr(),
        );
    } else {
    };
    if aom_alloc_frame_buffer(
        &raw mut (*pbi).tile_list_outbuf,
        output_frame_width,
        output_frame_height,
        (*(*cm).seq_params).subsampling_x,
        (*(*cm).seq_params).subsampling_y,
        ((*(*cm).seq_params).use_highbitdepth as i32 != 0
            && (*(*cm).seq_params).bit_depth as u32 > AOM_BITS_8 as i32 as u32) as i32,
        0,
        (*cm).features.byte_alignment,
        0 != 0,
        0,
    ) != 0
    {
        aom_internal_error(
            &raw mut (*pbi).error as *mut aom_internal_error_info,
            AOM_CODEC_MEM_ERROR,
            b"Failed to allocate the tile list output buffer\0" as *const u8
                as *const core::ffi::c_char,
        );
    }
}
unsafe extern "C-unwind" fn yv12_tile_copy(
    src: *const YV12_BUFFER_CONFIG,
    hstart1: i32,
    hend1: i32,
    vstart1: i32,
    vend1: i32,
    dst: *mut YV12_BUFFER_CONFIG,
    hstart2: i32,
    vstart2: i32,
    plane: i32,
) {
    let src_stride: i32 = if plane > 0 {
        (*src).c2rust_unnamed_3.strides[1]
    } else {
        (*src).c2rust_unnamed_3.strides[0]
    };
    let dst_stride: i32 = if plane > 0 {
        (*dst).c2rust_unnamed_3.strides[1]
    } else {
        (*dst).c2rust_unnamed_3.strides[0]
    };
    let mut row: i32 = 0;
    let mut col: i32 = 0;
    if cfg!(debug_assertions) as i32 != 0 && (*src).flags & 8 == 0 {
        crate::platform::ferrisma_assert_fail(
            b"src->flags & YV12_FLAG_HIGHBITDEPTH\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/obu.c\0" as *const u8 as *const core::ffi::c_char,
            412 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"yv12_tile_copy\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && (*dst).flags & 8 != 0 {
        crate::platform::ferrisma_assert_fail(
            b"!(dst->flags & YV12_FLAG_HIGHBITDEPTH)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/obu.c\0" as *const u8 as *const core::ffi::c_char,
            413 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"yv12_tile_copy\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut src16: *const u16 = ((((*src).c2rust_unnamed_4.buffers[plane as usize])
        .offset((vstart1 * src_stride) as isize)
        .offset(hstart1 as isize) as usize)
        << 1) as *mut u16;
    let mut dst8: *mut u8 = ((*dst).c2rust_unnamed_4.buffers[plane as usize])
        .offset((vstart2 * dst_stride) as isize)
        .offset(hstart2 as isize);
    row = vstart1;
    while row < vend1 {
        col = 0;
        while col < hend1 - hstart1 {
            let fresh1 = src16;
            src16 = src16.offset(1);
            let fresh2 = dst8;
            dst8 = dst8.offset(1);
            *fresh2 = *fresh1 as u8;
            col += 1;
        }
        src16 = src16.offset((src_stride - (hend1 - hstart1)) as isize);
        dst8 = dst8.offset((dst_stride - (hend1 - hstart1)) as isize);
        row += 1;
    }
}
unsafe extern "C-unwind" fn copy_decoded_tile_to_tile_list_buffer(
    pbi: *mut AV1Decoder,
    tile_idx: i32,
    tile_width_in_pixels: i32,
    tile_height_in_pixels: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let ssy: i32 = (*(*cm).seq_params).subsampling_y;
    let ssx: i32 = (*(*cm).seq_params).subsampling_x;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let cur_frame: *mut YV12_BUFFER_CONFIG = &raw mut (*(*cm).cur_frame).buf;
    let tr: i32 = tile_idx / ((*pbi).output_frame_width_in_tiles_minus_1 + 1);
    let tc: i32 = tile_idx % ((*pbi).output_frame_width_in_tiles_minus_1 + 1);
    let mut plane: i32 = 0;
    plane = 0;
    while plane < num_planes {
        let shift_x: i32 = if plane > 0 { ssx } else { 0 };
        let shift_y: i32 = if plane > 0 { ssy } else { 0 };
        let h: i32 = tile_height_in_pixels >> shift_y;
        let w: i32 = tile_width_in_pixels >> shift_x;
        let vstart1: i32 = (*pbi).dec_tile_row * h;
        let vend1: i32 = vstart1 + h;
        let hstart1: i32 = (*pbi).dec_tile_col * w;
        let hend1: i32 = hstart1 + w;
        let vstart2: i32 = tr * h;
        let hstart2: i32 = tc * w;
        if (*(*cm).seq_params).use_highbitdepth as i32 != 0
            && (*(*cm).seq_params).bit_depth as u32 == AOM_BITS_8 as i32 as u32
        {
            yv12_tile_copy(
                cur_frame,
                hstart1,
                hend1,
                vstart1,
                vend1,
                &raw mut (*pbi).tile_list_outbuf,
                hstart2,
                vstart2,
                plane,
            );
        } else {
            match plane {
                0 => {
                    aom_yv12_partial_copy_y_c(
                        cur_frame,
                        hstart1,
                        hend1,
                        vstart1,
                        vend1,
                        &raw mut (*pbi).tile_list_outbuf,
                        hstart2,
                        vstart2,
                    );
                }
                1 => {
                    aom_yv12_partial_copy_u_c(
                        cur_frame,
                        hstart1,
                        hend1,
                        vstart1,
                        vend1,
                        &raw mut (*pbi).tile_list_outbuf,
                        hstart2,
                        vstart2,
                    );
                }
                2 => {
                    aom_yv12_partial_copy_v_c(
                        cur_frame,
                        hstart1,
                        hend1,
                        vstart1,
                        vend1,
                        &raw mut (*pbi).tile_list_outbuf,
                        hstart2,
                        vstart2,
                    );
                }
                _ => {
                    if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                        crate::platform::ferrisma_assert_fail(
                            b"0\0" as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/decoder/obu.c\0" as *const u8
                                as *const core::ffi::c_char,
                            474 as u32,
                            (::core::mem::transmute::<[u8; 38], [core::ffi::c_char; 38]>(
                                *b"copy_decoded_tile_to_tile_list_buffer\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                }
            }
        }
        plane += 1;
    }
}
unsafe extern "C-unwind" fn read_and_decode_one_tile_list(
    pbi: *mut AV1Decoder,
    rb: *mut aom_read_bit_buffer,
    mut data: *const u8,
    data_end: *const u8,
    p_data_end: *mut *const u8,
    frame_decoding_finished: *mut i32,
) -> u32 {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let mut tile_list_payload_size: u32 = 0 as u32;
    let num_tiles: i32 = (*cm).tiles.cols * (*cm).tiles.rows;
    let start_tile: i32 = 0;
    let end_tile: i32 = num_tiles - 1;
    let mut i: i32 = 0;
    (*pbi).output_frame_width_in_tiles_minus_1 = aom_rb_read_literal(rb, 8);
    (*pbi).output_frame_height_in_tiles_minus_1 = aom_rb_read_literal(rb, 8);
    (*pbi).tile_count_minus_1 = aom_rb_read_literal(rb, 16);
    if (*pbi).tile_count_minus_1 + 1
        > ((*pbi).output_frame_width_in_tiles_minus_1 + 1)
            * ((*pbi).output_frame_height_in_tiles_minus_1 + 1)
    {
        (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
        return 0 as u32;
    }
    if (*pbi).tile_count_minus_1 > MAX_TILES - 1 {
        (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
        return 0 as u32;
    }
    let mut tile_width: i32 = 0;
    let mut tile_height: i32 = 0;
    if !av1_get_uniform_tile_size(cm, &raw mut tile_width, &raw mut tile_height) {
        (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
        return 0 as u32;
    }
    let tile_width_in_pixels: i32 = tile_width * MI_SIZE;
    let tile_height_in_pixels: i32 = tile_height * MI_SIZE;
    alloc_tile_list_buffer(pbi, tile_width_in_pixels, tile_height_in_pixels);
    let tile_list_info_bytes: u32 = 4 as u32;
    tile_list_payload_size = tile_list_payload_size.wrapping_add(tile_list_info_bytes);
    data = data.offset(tile_list_info_bytes as isize);
    let mut tile_idx: i32 = 0;
    i = 0;
    while i <= (*pbi).tile_count_minus_1 {
        (*rb).bit_offset = 0 as u32;
        (*rb).bit_buffer = data;
        let tile_info_bytes: u32 = 5 as u32;
        let ref_idx: i32 = aom_rb_read_literal(rb, 8);
        if ref_idx >= MAX_EXTERNAL_REFERENCES {
            (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
            return 0 as u32;
        }
        av1_set_reference_dec(
            cm,
            (*cm).remapped_ref_idx[0],
            1,
            &raw mut *((*pbi).ext_refs.refs).as_mut_ptr().offset(ref_idx as isize),
        );
        (*pbi).dec_tile_row = aom_rb_read_literal(rb, 8);
        (*pbi).dec_tile_col = aom_rb_read_literal(rb, 8);
        if (*pbi).dec_tile_row < 0
            || (*pbi).dec_tile_col < 0
            || (*pbi).dec_tile_row >= (*cm).tiles.rows
            || (*pbi).dec_tile_col >= (*cm).tiles.cols
        {
            (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
            return 0 as u32;
        }
        (*pbi).coded_tile_data_size = (aom_rb_read_literal(rb, 16) + 1) as u32;
        data = data.offset(tile_info_bytes as isize);
        if (data_end.offset_from(data) as isize as usize) < (*pbi).coded_tile_data_size as usize {
            (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
            return 0 as u32;
        }
        av1_decode_tg_tiles_and_wrapup(
            pbi as *mut AV1Decoder,
            data,
            data.offset((*pbi).coded_tile_data_size as isize),
            p_data_end,
            start_tile,
            end_tile,
            0,
        );
        let tile_payload_size: u32 = (*p_data_end).offset_from(data) as isize as u32;
        tile_list_payload_size =
            tile_list_payload_size.wrapping_add(tile_info_bytes.wrapping_add(tile_payload_size));
        data = *p_data_end;
        if cfg!(debug_assertions) as i32 != 0 && !(data <= data_end) {
            crate::platform::ferrisma_assert_fail(
                b"data <= data_end\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/obu.c\0" as *const u8 as *const core::ffi::c_char,
                573 as u32,
                (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                    *b"read_and_decode_one_tile_list\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        copy_decoded_tile_to_tile_list_buffer(
            pbi,
            tile_idx,
            tile_width_in_pixels,
            tile_height_in_pixels,
        );
        tile_idx += 1;
        i += 1;
    }
    *frame_decoding_finished = 1;
    return tile_list_payload_size;
}
unsafe extern "C-unwind" fn get_last_nonzero_byte_index(data: *const u8, sz: usize) -> i32 {
    let mut i: i32 = sz as i32 - 1;
    while i >= 0 && *data.offset(i as isize) as i32 == 0 {
        i -= 1;
    }
    return i;
}
unsafe extern "C-unwind" fn alloc_read_metadata(
    pbi: *mut AV1Decoder,
    metadata_type: OBU_METADATA_TYPE,
    data: *const u8,
    sz: usize,
    insert_flag: aom_metadata_insert_flags_t,
) {
    if ((*pbi).metadata).is_null() {
        (*pbi).metadata = aom_img_metadata_array_alloc(0 as usize);
        if ((*pbi).metadata).is_null() {
            aom_internal_error(
                &raw mut (*pbi).error as *mut aom_internal_error_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate metadata array\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    let metadata: *mut aom_metadata_t =
        aom_img_metadata_alloc(metadata_type as u32, data, sz, insert_flag);
    if metadata.is_null() {
        aom_internal_error(
            &raw mut (*pbi).error as *mut aom_internal_error_info,
            AOM_CODEC_MEM_ERROR,
            b"Error allocating metadata\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    let metadata_array: *mut *mut aom_metadata_t = realloc(
        (*(*pbi).metadata).metadata_array as *mut core::ffi::c_void,
        ((*(*pbi).metadata).sz)
            .wrapping_add(1 as usize)
            .wrapping_mul(::core::mem::size_of::<*mut aom_metadata_t>() as usize),
    ) as *mut *mut aom_metadata_t;
    if metadata_array.is_null() {
        aom_img_metadata_free(metadata);
        aom_internal_error(
            &raw mut (*pbi).error as *mut aom_internal_error_info,
            AOM_CODEC_MEM_ERROR,
            b"Error growing metadata array\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    (*(*pbi).metadata).metadata_array = metadata_array;
    let fresh3 =
        &raw mut *((*(*pbi).metadata).metadata_array).offset((*(*pbi).metadata).sz as isize);
    *fresh3 = metadata;
    (*(*pbi).metadata).sz = ((*(*pbi).metadata).sz).wrapping_add(1);
}
unsafe extern "C-unwind" fn read_metadata_itut_t35(
    pbi: *mut AV1Decoder,
    data: *const u8,
    sz: usize,
    has_obu_extension_header: bool,
) {
    if sz == 0 as usize {
        aom_internal_error(
            &raw mut (*pbi).error as *mut aom_internal_error_info,
            AOM_CODEC_CORRUPT_FRAME,
            b"itu_t_t35_country_code is missing\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    let mut country_code_size: i32 = 1;
    if *data as i32 == 0xff {
        if sz == 1 as usize {
            aom_internal_error(
                &raw mut (*pbi).error as *mut aom_internal_error_info,
                AOM_CODEC_CORRUPT_FRAME,
                b"itu_t_t35_country_code_extension_byte is missing\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
        country_code_size += 1;
    }
    let end_index: i32 = get_last_nonzero_byte_index(data, sz);
    if end_index < country_code_size {
        aom_internal_error(
            &raw mut (*pbi).error as *mut aom_internal_error_info,
            AOM_CODEC_CORRUPT_FRAME,
            b"No trailing bits found in ITU-T T.35 metadata OBU\0" as *const u8
                as *const core::ffi::c_char,
        );
    }
    if *data.offset(end_index as isize) as i32 != 0x80 {
        aom_internal_error(
            &raw mut (*pbi).error as *mut aom_internal_error_info,
            AOM_CODEC_CORRUPT_FRAME,
            b"The last nonzero byte of the ITU-T T.35 metadata OBU is 0x%02x, should be 0x80.\0"
                as *const u8 as *const core::ffi::c_char,
            *data.offset(end_index as isize) as i32,
        );
    }
    alloc_read_metadata(
        pbi,
        OBU_METADATA_TYPE_ITUT_T35,
        data,
        end_index as usize,
        (if has_obu_extension_header as i32 != 0 {
            AOM_MIF_ANY_FRAME_LAYER_SPECIFIC as i32
        } else {
            AOM_MIF_ANY_FRAME as i32
        }) as aom_metadata_insert_flags_t,
    );
}
unsafe extern "C-unwind" fn read_metadata_hdr_cll(
    pbi: *mut AV1Decoder,
    data: *const u8,
    sz: usize,
) -> usize {
    let kHdrCllPayloadSize: usize = 4 as usize;
    if sz < kHdrCllPayloadSize {
        aom_internal_error(
            &raw mut (*pbi).error as *mut aom_internal_error_info,
            AOM_CODEC_CORRUPT_FRAME,
            b"Incorrect HDR CLL metadata payload size\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    alloc_read_metadata(
        pbi,
        OBU_METADATA_TYPE_HDR_CLL,
        data,
        kHdrCllPayloadSize,
        AOM_MIF_ANY_FRAME,
    );
    return kHdrCllPayloadSize;
}
unsafe extern "C-unwind" fn read_metadata_hdr_mdcv(
    pbi: *mut AV1Decoder,
    data: *const u8,
    sz: usize,
) -> usize {
    let kMdcvPayloadSize: usize = 24 as usize;
    if sz < kMdcvPayloadSize {
        aom_internal_error(
            &raw mut (*pbi).error as *mut aom_internal_error_info,
            AOM_CODEC_CORRUPT_FRAME,
            b"Incorrect HDR MDCV metadata payload size\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    alloc_read_metadata(
        pbi,
        OBU_METADATA_TYPE_HDR_MDCV,
        data,
        kMdcvPayloadSize,
        AOM_MIF_ANY_FRAME,
    );
    return kMdcvPayloadSize;
}
unsafe extern "C-unwind" fn scalability_structure(rb: *mut aom_read_bit_buffer) {
    let spatial_layers_cnt_minus_1: i32 = aom_rb_read_literal(rb, 2) as i32;
    let spatial_layer_dimensions_present_flag: i32 = aom_rb_read_bit(rb) as i32;
    let spatial_layer_description_present_flag: i32 = aom_rb_read_bit(rb) as i32;
    let temporal_group_description_present_flag: i32 = aom_rb_read_bit(rb) as i32;
    aom_rb_read_literal(rb, 3);
    if spatial_layer_dimensions_present_flag != 0 {
        let mut i: i32 = 0;
        while i <= spatial_layers_cnt_minus_1 {
            aom_rb_read_literal(rb, 16);
            aom_rb_read_literal(rb, 16);
            i += 1;
        }
    }
    if spatial_layer_description_present_flag != 0 {
        let mut i_0: i32 = 0;
        while i_0 <= spatial_layers_cnt_minus_1 {
            aom_rb_read_literal(rb, 8);
            i_0 += 1;
        }
    }
    if temporal_group_description_present_flag != 0 {
        let temporal_group_size: i32 = aom_rb_read_literal(rb, 8) as i32;
        let mut i_1: i32 = 0;
        while i_1 < temporal_group_size {
            aom_rb_read_literal(rb, 3);
            aom_rb_read_bit(rb);
            aom_rb_read_bit(rb);
            let temporal_group_ref_cnt: i32 = aom_rb_read_literal(rb, 3) as i32;
            let mut j: i32 = 0;
            while j < temporal_group_ref_cnt {
                aom_rb_read_literal(rb, 8);
                j += 1;
            }
            i_1 += 1;
        }
    }
}
unsafe extern "C-unwind" fn read_metadata_scalability(rb: *mut aom_read_bit_buffer) {
    let scalability_mode_idc: i32 = aom_rb_read_literal(rb, 8) as i32;
    if scalability_mode_idc == SCALABILITY_SS as i32 {
        scalability_structure(rb);
    }
}
unsafe extern "C-unwind" fn read_metadata_timecode(rb: *mut aom_read_bit_buffer) {
    aom_rb_read_literal(rb, 5);
    let full_timestamp_flag: i32 = aom_rb_read_bit(rb) as i32;
    aom_rb_read_bit(rb);
    aom_rb_read_bit(rb);
    aom_rb_read_literal(rb, 9);
    if full_timestamp_flag != 0 {
        aom_rb_read_literal(rb, 6);
        aom_rb_read_literal(rb, 6);
        aom_rb_read_literal(rb, 5);
    } else {
        let seconds_flag: i32 = aom_rb_read_bit(rb) as i32;
        if seconds_flag != 0 {
            aom_rb_read_literal(rb, 6);
            let minutes_flag: i32 = aom_rb_read_bit(rb) as i32;
            if minutes_flag != 0 {
                aom_rb_read_literal(rb, 6);
                let hours_flag: i32 = aom_rb_read_bit(rb) as i32;
                if hours_flag != 0 {
                    aom_rb_read_literal(rb, 5);
                }
            }
        }
    }
    let time_offset_length: i32 = aom_rb_read_literal(rb, 5) as i32;
    if time_offset_length != 0 {
        aom_rb_read_literal(rb, time_offset_length);
    }
}
unsafe extern "C-unwind" fn get_last_nonzero_byte(data: *const u8, sz: usize) -> u8 {
    let mut i: usize = sz;
    while i != 0 as usize {
        i = i.wrapping_sub(1);
        if *data.offset(i as isize) as i32 != 0 {
            return *data.offset(i as isize);
        }
    }
    return 0 as u8;
}
unsafe extern "C-unwind" fn read_metadata(
    pbi: *mut AV1Decoder,
    data: *const u8,
    sz: usize,
    has_obu_extension_header: bool,
) -> usize {
    let mut type_length: usize = 0;
    let mut type_value: u64 = 0;
    if aom_uleb_decode(data, sz, &raw mut type_value, &raw mut type_length) < 0 {
        (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
        return 0 as usize;
    }
    let metadata_type: OBU_METADATA_TYPE = type_value as OBU_METADATA_TYPE;
    if metadata_type as u32 == 0 as u32 || metadata_type as u32 >= 6 as u32 {
        if get_last_nonzero_byte(
            data.offset(type_length as isize),
            sz.wrapping_sub(type_length),
        ) as i32
            == 0
        {
            (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
            return 0 as usize;
        }
        return sz;
    }
    if metadata_type as u32 == OBU_METADATA_TYPE_ITUT_T35 as i32 as u32 {
        read_metadata_itut_t35(
            pbi,
            data.offset(type_length as isize),
            sz.wrapping_sub(type_length),
            has_obu_extension_header,
        );
        return sz;
    } else if metadata_type as u32 == OBU_METADATA_TYPE_HDR_CLL as i32 as u32 {
        let bytes_read: usize = type_length.wrapping_add(read_metadata_hdr_cll(
            pbi,
            data.offset(type_length as isize),
            sz.wrapping_sub(type_length),
        ));
        if get_last_nonzero_byte(
            data.offset(bytes_read as isize),
            sz.wrapping_sub(bytes_read),
        ) as i32
            != 0x80
        {
            (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
            return 0 as usize;
        }
        return sz;
    } else if metadata_type as u32 == OBU_METADATA_TYPE_HDR_MDCV as i32 as u32 {
        let bytes_read_0: usize = type_length.wrapping_add(read_metadata_hdr_mdcv(
            pbi,
            data.offset(type_length as isize),
            sz.wrapping_sub(type_length),
        ));
        if get_last_nonzero_byte(
            data.offset(bytes_read_0 as isize),
            sz.wrapping_sub(bytes_read_0),
        ) as i32
            != 0x80
        {
            (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
            return 0 as usize;
        }
        return sz;
    }
    let mut rb: aom_read_bit_buffer = aom_read_bit_buffer {
        bit_buffer: 0 as *const u8,
        bit_buffer_end: 0 as *const u8,
        bit_offset: 0,
        error_handler_data: 0 as *mut core::ffi::c_void,
        error_handler: None,
    };
    av1_init_read_bit_buffer(
        pbi as *mut AV1Decoder,
        &raw mut rb,
        data.offset(type_length as isize),
        data.offset(sz as isize),
    );
    if metadata_type as u32 == OBU_METADATA_TYPE_SCALABILITY as i32 as u32 {
        read_metadata_scalability(&raw mut rb);
    } else {
        if cfg!(debug_assertions) as i32 != 0
            && !(metadata_type as u32 == OBU_METADATA_TYPE_TIMECODE as i32 as u32)
        {
            crate::platform::ferrisma_assert_fail(
                b"metadata_type == OBU_METADATA_TYPE_TIMECODE\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/obu.c\0" as *const u8 as *const core::ffi::c_char,
                835 as u32,
                (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"read_metadata\0"))
                    .as_ptr(),
            );
        } else {
        };
        read_metadata_timecode(&raw mut rb);
    }
    if av1_check_trailing_bits(pbi as *mut AV1Decoder, &raw mut rb) != 0 {
        return 0 as usize;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(rb.bit_offset & 7 as u32 == 0 as u32) {
        crate::platform::ferrisma_assert_fail(
            b"(rb.bit_offset & 7) == 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/obu.c\0" as *const u8 as *const core::ffi::c_char,
            842 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"read_metadata\0"))
                .as_ptr(),
        );
    } else {
    };
    return type_length.wrapping_add((rb.bit_offset >> 3) as usize);
}
unsafe extern "C-unwind" fn read_padding(
    error_info: *mut aom_internal_error_info,
    data: *const u8,
    sz: usize,
) -> usize {
    if sz > 0 as usize {
        let last_nonzero_byte: u8 = get_last_nonzero_byte(data, sz) as u8;
        if last_nonzero_byte as i32 != 0x80 {
            (*error_info).error_code = AOM_CODEC_CORRUPT_FRAME;
            return 0 as usize;
        }
    }
    return sz;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_decode_frame_from_obus"
)]
pub unsafe extern "C-unwind" fn aom_decode_frame_from_obus(
    pbi: *mut AV1Decoder,
    mut data: *const u8,
    data_end: *const u8,
    p_data_end: *mut *const u8,
) -> i32 {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let mut frame_decoding_finished: i32 = 0;
    let mut is_first_tg_obu_received: i32 = 1;
    let mut frame_header: *const u8 = data;
    let mut frame_header_size: u32 = 0 as u32;
    let mut obu_header: ObuHeader = ObuHeader {
        size: 0,
        type_0: 0 as OBU_TYPE,
        has_size_field: 0,
        has_extension: 0,
        temporal_layer_id: 0,
        spatial_layer_id: 0,
    };
    if cfg!(debug_assertions) as i32 != 0 && (*pbi).error.setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"pbi->error.setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/obu.c\0" as *const u8 as *const core::ffi::c_char,
            889 as u32,
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"aom_decode_frame_from_obus\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    memset(
        &raw mut obu_header as *mut ObuHeader as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<ObuHeader>() as usize,
    );
    (*pbi).seen_frame_header = 0;
    (*pbi).next_start_tile = 0;
    (*pbi).num_tile_groups = 0;
    if data_end < data {
        (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
        return -1;
    }
    if (*cm).tiles.large_scale == 0 {
        (*pbi).camera_frame_header_ready = 0;
    }
    while frame_decoding_finished == 0
        && (*pbi).error.error_code as u32 == AOM_CODEC_OK as i32 as u32
    {
        let mut rb: aom_read_bit_buffer = aom_read_bit_buffer {
            bit_buffer: 0 as *const u8,
            bit_buffer_end: 0 as *const u8,
            bit_offset: 0,
            error_handler_data: 0 as *mut core::ffi::c_void,
            error_handler: None,
        };
        let mut payload_size: usize = 0 as usize;
        let mut decoded_payload_size: usize = 0 as usize;
        let mut obu_payload_offset: usize = 0 as usize;
        let mut bytes_read: usize = 0 as usize;
        let bytes_available: usize = data_end.offset_from(data) as isize as usize;
        if bytes_available == 0 as usize && (*pbi).seen_frame_header == 0 {
            *p_data_end = data;
            (*pbi).error.error_code = AOM_CODEC_OK;
            break;
        } else {
            let status: aom_codec_err_t = aom_read_obu_header_and_size(
                data,
                bytes_available,
                (*pbi).is_annexb,
                &raw mut obu_header,
                &raw mut payload_size,
                &raw mut bytes_read,
            );
            if status as u32 != AOM_CODEC_OK as i32 as u32 {
                (*pbi).error.error_code = status;
                return -1;
            }
            (*pbi).obu_size_hdr.data = data.offset(obu_header.size as isize);
            (*pbi).obu_size_hdr.size = bytes_read.wrapping_sub(obu_header.size);
            data = data.offset(bytes_read as isize);
            if (data_end.offset_from(data) as isize as usize) < payload_size {
                (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
                return -1;
            }
            (*cm).temporal_layer_id = obu_header.temporal_layer_id;
            (*cm).spatial_layer_id = obu_header.spatial_layer_id;
            if obu_header.type_0 as i32 != OBU_TEMPORAL_DELIMITER as i32
                && obu_header.type_0 as i32 != OBU_SEQUENCE_HEADER as i32
            {
                if is_obu_in_current_operating_point(pbi as *mut AV1Decoder, &raw mut obu_header)
                    == 0
                {
                    data = data.offset(payload_size as isize);
                    continue;
                }
            }
            av1_init_read_bit_buffer(pbi, &raw mut rb, data, data.offset(payload_size as isize));
            let current_block_123: u64;
            match obu_header.type_0 as i32 {
                2 => {
                    decoded_payload_size = read_temporal_delimiter_obu() as usize;
                    if (*pbi).seen_frame_header != 0 {
                        (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
                        return -1;
                    }
                    current_block_123 = 0;
                }
                1 => {
                    decoded_payload_size =
                        read_sequence_header_obu(pbi as *mut AV1Decoder, &raw mut rb) as usize;
                    if (*pbi).error.error_code as u32 != AOM_CODEC_OK as i32 as u32 {
                        return -1;
                    }
                    if (*pbi).sequence_header_changed != 0 && (*pbi).seen_frame_header != 0 {
                        (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
                        return -1;
                    }
                    current_block_123 = 0;
                }
                3 | 7 | 6 => {
                    if obu_header.type_0 as i32 == OBU_REDUNDANT_FRAME_HEADER as i32 {
                        if (*pbi).seen_frame_header == 0 {
                            (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
                            return -1;
                        }
                    } else if (*pbi).seen_frame_header != 0 {
                        (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
                        return -1;
                    }
                    if (*pbi).seen_frame_header == 0
                        || (*cm).tiles.large_scale != 0
                            && (*pbi).camera_frame_header_ready == 0
                            && obu_header.type_0 as i32 != OBU_REDUNDANT_FRAME_HEADER as i32
                    {
                        frame_header_size = read_frame_header_obu(
                            pbi as *mut AV1Decoder,
                            &raw mut rb,
                            data,
                            p_data_end,
                            (obu_header.type_0 as i32 != OBU_FRAME as i32) as i32,
                        );
                        frame_header = data;
                        (*pbi).seen_frame_header = 1;
                        if (*pbi).ext_tile_debug == 0 && (*cm).tiles.large_scale != 0 {
                            (*pbi).camera_frame_header_ready = 1;
                        }
                    } else {
                        if frame_header_size as usize > payload_size
                            || memcmp(
                                data as *const core::ffi::c_void,
                                frame_header as *const core::ffi::c_void,
                                frame_header_size as usize,
                            ) != 0
                        {
                            (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
                            return -1;
                        }
                        if cfg!(debug_assertions) as i32 != 0 && !(rb.bit_offset == 0 as u32) {
                            crate::platform::ferrisma_assert_fail(
                                b"rb.bit_offset == 0\0" as *const u8 as *const core::ffi::c_char,
                                b"upstream/aom/av1/decoder/obu.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                1007 as u32,
                                (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                                    *b"aom_decode_frame_from_obus\0",
                                ))
                                .as_ptr(),
                            );
                        } else {
                        };
                        rb.bit_offset = (8 as u32).wrapping_mul(frame_header_size);
                    }
                    decoded_payload_size = frame_header_size as usize;
                    (*pbi).frame_header_size = frame_header_size as usize;
                    (*(*cm).cur_frame).temporal_id = obu_header.temporal_layer_id;
                    (*(*cm).cur_frame).spatial_id = obu_header.spatial_layer_id;
                    if (*cm).show_existing_frame != 0 {
                        if obu_header.type_0 as i32 == OBU_FRAME as i32 {
                            (*pbi).error.error_code = AOM_CODEC_UNSUP_BITSTREAM;
                            return -1;
                        }
                        frame_decoding_finished = 1;
                        (*pbi).seen_frame_header = 0;
                        if (*cm).show_frame != 0
                            && (*(*cm).seq_params).order_hint_info.enable_order_hint == 0
                        {
                            (*cm).current_frame.frame_number =
                                ((*cm).current_frame.frame_number).wrapping_add(1);
                        }
                        current_block_123 = 0;
                    } else if (*pbi).ext_tile_debug == 0 && (*pbi).camera_frame_header_ready != 0 {
                        frame_decoding_finished = 1;
                        decoded_payload_size = payload_size;
                        *p_data_end = data_end;
                        current_block_123 = 0;
                    } else if obu_header.type_0 as i32 != OBU_FRAME as i32 {
                        current_block_123 = 0;
                    } else {
                        obu_payload_offset = frame_header_size as usize;
                        byte_alignment(&raw mut (*pbi).error, &raw mut rb);
                        current_block_123 = 1;
                    }
                }
                4 => {
                    current_block_123 = 1;
                }
                5 => {
                    decoded_payload_size = read_metadata(
                        pbi as *mut AV1Decoder,
                        data,
                        payload_size,
                        obu_header.has_extension != 0,
                    );
                    if (*pbi).error.error_code as u32 != AOM_CODEC_OK as i32 as u32 {
                        return -1;
                    }
                    current_block_123 = 0;
                }
                8 => {
                    if (*pbi).camera_frame_header_ready == 0 {
                        (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
                        return -1;
                    }
                    (*cm).tiles.large_scale = 1 as u32;
                    av1_set_single_tile_decoding_mode(cm);
                    decoded_payload_size = read_and_decode_one_tile_list(
                        pbi as *mut AV1Decoder,
                        &raw mut rb,
                        data,
                        data.offset(payload_size as isize),
                        p_data_end,
                        &raw mut frame_decoding_finished,
                    ) as usize;
                    if (*pbi).error.error_code as u32 != AOM_CODEC_OK as i32 as u32 {
                        return -1;
                    }
                    current_block_123 = 0;
                }
                15 => {
                    decoded_payload_size = read_padding(&raw mut (*pbi).error, data, payload_size);
                    if (*pbi).error.error_code as u32 != AOM_CODEC_OK as i32 as u32 {
                        return -1;
                    }
                    current_block_123 = 0;
                }
                _ => {
                    if payload_size > 0 as usize
                        && get_last_nonzero_byte(data, payload_size) as i32 == 0
                    {
                        (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
                        return -1;
                    }
                    decoded_payload_size = payload_size;
                    current_block_123 = 0;
                }
            }
            match current_block_123 {
                1 => {
                    if (*pbi).seen_frame_header == 0 {
                        (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
                        return -1;
                    }
                    if obu_payload_offset > payload_size {
                        (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
                        return -1;
                    }
                    decoded_payload_size =
                        decoded_payload_size.wrapping_add(read_one_tile_group_obu(
                            pbi as *mut AV1Decoder,
                            &raw mut rb,
                            is_first_tg_obu_received,
                            data.offset(obu_payload_offset as isize),
                            data.offset(payload_size as isize),
                            p_data_end,
                            &raw mut frame_decoding_finished,
                            (obu_header.type_0 as i32 == OBU_FRAME as i32) as i32,
                        ) as usize);
                    is_first_tg_obu_received = 0;
                    if frame_decoding_finished != 0 {
                        (*pbi).seen_frame_header = 0;
                        (*pbi).next_start_tile = 0;
                    }
                    (*pbi).num_tile_groups += 1;
                }
                _ => {}
            }
            if decoded_payload_size > payload_size {
                (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
                return -1;
            }
            while decoded_payload_size < payload_size {
                let fresh0 = decoded_payload_size;
                decoded_payload_size = decoded_payload_size.wrapping_add(1);
                let padding_byte: u8 = *data.offset(fresh0 as isize);
                if padding_byte as i32 != 0 {
                    (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
                    return -1;
                }
            }
            data = data.offset(payload_size as isize);
        }
    }
    if (*pbi).error.error_code as u32 != AOM_CODEC_OK as i32 as u32 {
        return -1;
    }
    return frame_decoding_finished;
}
