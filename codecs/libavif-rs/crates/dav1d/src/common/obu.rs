/*
 * Copyright © 2018-2021, VideoLAN and dav1d authors
 * Copyright © 2018, Two Orioles, LLC
 * All rights reserved.
 *
 * Redistribution and use in source and binary forms, with or without
 * modification, are permitted provided that the following conditions are met:
 *
 * 1. Redistributions of source code must retain the above copyright notice, this
 *    list of conditions and the following disclaimer.
 *
 * 2. Redistributions in binary form must reproduce the above copyright notice,
 *    this list of conditions and the following disclaimer in the documentation
 *    and/or other materials provided with the distribution.
 *
 * THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND
 * ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
 * WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
 * DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE LIABLE FOR
 * ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
 * (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
 * LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
 * ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
 * (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
 * SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
 */

// Ported from upstream/dav1d/src/obu.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::common::cdf::{dav1d_cdf_thread_ref, dav1d_cdf_thread_unref};
use crate::common::data::{dav1d_data_props_copy, dav1d_data_ref, dav1d_data_unref_internal};
use crate::common::decode::dav1d_submit_frame;
use crate::common::getbits::{
    dav1d_get_bit, dav1d_get_bits, dav1d_get_bits_subexp, dav1d_get_sbits, dav1d_get_uleb128,
    dav1d_get_uniform, dav1d_get_vlc, dav1d_init_get_bits,
};
use crate::common::log::dav1d_log;
use crate::common::picture::{
    dav1d_picture_copy_props, dav1d_picture_free_itut_t35, dav1d_picture_get_event_flags,
    dav1d_thread_picture_ref, dav1d_thread_picture_unref,
};
use crate::common::r#ref::{dav1d_ref_create, dav1d_ref_create_using_pool, dav1d_ref_dec};
use crate::common::tables::dav1d_default_wm_params;
use crate::types::*;
use libc::{malloc, memcmp, memcpy, memset, realloc};

use crate::platform::{pthread_cond_wait, pthread_mutex_lock, pthread_mutex_unlock};
#[inline]
unsafe extern "C" fn clz(mask: u32) -> i32 {
    return mask.leading_zeros() as i32;
}
#[inline]
unsafe extern "C" fn imax(a: i32, b: i32) -> i32 {
    return if a > b { a } else { b };
}
#[inline]
unsafe extern "C" fn imin(a: i32, b: i32) -> i32 {
    return if a < b { a } else { b };
}
#[inline]
unsafe extern "C" fn iclip(v: i32, min: i32, max: i32) -> i32 {
    return if v < min {
        min
    } else if v > max {
        max
    } else {
        v
    };
}
#[inline]
unsafe extern "C" fn iclip_u8(v: i32) -> i32 {
    return iclip(v, 0, 255);
}
#[inline]
unsafe extern "C" fn ulog2(v: u32) -> i32 {
    return 31 ^ clz(v);
}
#[inline]
unsafe extern "C" fn dav1d_ref_init(
    ref_0: *mut Dav1dRef,
    ptr: *const core::ffi::c_void,
    free_callback: Option<unsafe extern "C" fn(*const u8, *mut core::ffi::c_void) -> ()>,
    user_data: *mut core::ffi::c_void,
    free_ref: i32,
) -> *mut Dav1dRef {
    (*ref_0).data = core::ptr::null_mut::<core::ffi::c_void>();
    (*ref_0).const_data = ptr;
    *&raw mut (*ref_0).ref_cnt = 1;
    (*ref_0).free_ref = free_ref;
    (*ref_0).free_callback = free_callback;
    (*ref_0).user_data = user_data;
    return ref_0;
}
#[inline]
unsafe extern "C" fn dav1d_ref_inc(ref_0: *mut Dav1dRef) {
    crate::platform::atomic_xadd_relaxed(&raw mut (*ref_0).ref_cnt, 1);
}
#[inline]
unsafe extern "C" fn dav1d_ref_is_writable(ref_0: *mut Dav1dRef) -> i32 {
    return (crate::platform::atomic_load_seqcst(&raw mut (*ref_0).ref_cnt as *mut atomic_int) == 1
        && !((*ref_0).data).is_null()) as i32;
}
#[inline]
unsafe extern "C" fn get_poc_diff(order_hint_n_bits: i32, poc0: i32, poc1: i32) -> i32 {
    if order_hint_n_bits == 0 {
        return 0;
    }
    let mask: i32 = 1 << order_hint_n_bits - 1;
    let diff: i32 = poc0 - poc1;
    return (diff & mask - 1) - (diff & mask);
}
#[inline]
unsafe extern "C" fn dav1d_bytealign_get_bits(c: *mut GetBits) {
    if !((*c).bits_left <= 7) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"dav1d_bytealign_get_bits\0",
            ))
            .as_ptr(),
            b"getbits.h\0" as *const u8 as *const core::ffi::c_char,
            60,
            b"c->bits_left <= 7\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    (*c).bits_left = 0;
    (*c).state = 0 as u64;
}
unsafe extern "C" fn check_trailing_bits(gb: *mut GetBits, strict_std_compliance: i32) -> i32 {
    let trailing_one_bit: i32 = dav1d_get_bit(gb) as i32;
    if (*gb).error != 0 {
        return -22;
    }
    if strict_std_compliance == 0 {
        return 0;
    }
    if trailing_one_bit == 0 || (*gb).state != 0 {
        return -22;
    }
    let mut size: isize = ((*gb).ptr_end).offset_from((*gb).ptr) as isize;
    while size > 0 as isize && *((*gb).ptr).offset((size - 1 as isize) as isize) as i32 == 0 {
        size -= 1;
    }
    if size != 0 {
        return -22;
    }
    return 0;
}
#[inline(never)]
unsafe extern "C" fn parse_seq_hdr(
    hdr: *mut Dav1dSequenceHeader,
    gb: *mut GetBits,
    strict_std_compliance: i32,
) -> i32 {
    let mut current_block: u64;
    memset(
        hdr as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<Dav1dSequenceHeader>() as usize,
    );
    (*hdr).profile = dav1d_get_bits(gb, 3) as u8;
    if !((*hdr).profile as i32 > 2) {
        (*hdr).still_picture = dav1d_get_bit(gb) as u8;
        (*hdr).reduced_still_picture_header = dav1d_get_bit(gb) as u8;
        if !((*hdr).reduced_still_picture_header as i32 != 0 && (*hdr).still_picture == 0) {
            if (*hdr).reduced_still_picture_header != 0 {
                (*hdr).num_operating_points = 1 as u8;
                (*hdr).operating_points[0].major_level = dav1d_get_bits(gb, 3) as u8;
                (*hdr).operating_points[0].minor_level = dav1d_get_bits(gb, 2) as u8;
                (*hdr).operating_points[0].initial_display_delay = 10 as u8;
                current_block = 0;
            } else {
                (*hdr).timing_info_present = dav1d_get_bit(gb) as u8;
                if (*hdr).timing_info_present != 0 {
                    (*hdr).num_units_in_tick = dav1d_get_bits(gb, 32) as u32;
                    (*hdr).time_scale = dav1d_get_bits(gb, 32) as u32;
                    if strict_std_compliance != 0
                        && ((*hdr).num_units_in_tick == 0 || (*hdr).time_scale == 0)
                    {
                        current_block = 1;
                    } else {
                        (*hdr).equal_picture_interval = dav1d_get_bit(gb) as u8;
                        if (*hdr).equal_picture_interval != 0 {
                            let num_ticks_per_picture: u32 = dav1d_get_vlc(gb) as u32;
                            if num_ticks_per_picture == u32::MAX {
                                current_block = 1;
                            } else {
                                (*hdr).num_ticks_per_picture =
                                    num_ticks_per_picture.wrapping_add(1 as u32) as u32;
                                current_block = 2;
                            }
                        } else {
                            current_block = 2;
                        }
                        match current_block {
                            1 => {}
                            _ => {
                                (*hdr).decoder_model_info_present = dav1d_get_bit(gb) as u8;
                                if (*hdr).decoder_model_info_present != 0 {
                                    (*hdr).encoder_decoder_buffer_delay_length =
                                        (dav1d_get_bits(gb, 5)).wrapping_add(1 as u32) as u8;
                                    (*hdr).num_units_in_decoding_tick =
                                        dav1d_get_bits(gb, 32) as u32;
                                    if strict_std_compliance != 0
                                        && (*hdr).num_units_in_decoding_tick == 0
                                    {
                                        current_block = 1;
                                    } else {
                                        (*hdr).buffer_removal_delay_length =
                                            (dav1d_get_bits(gb, 5)).wrapping_add(1 as u32) as u8;
                                        (*hdr).frame_presentation_delay_length =
                                            (dav1d_get_bits(gb, 5)).wrapping_add(1 as u32) as u8;
                                        current_block = 3;
                                    }
                                } else {
                                    current_block = 3;
                                }
                            }
                        }
                    }
                } else {
                    current_block = 3;
                }
                match current_block {
                    1 => {}
                    _ => {
                        (*hdr).display_model_info_present = dav1d_get_bit(gb) as u8;
                        (*hdr).num_operating_points =
                            (dav1d_get_bits(gb, 5)).wrapping_add(1 as u32) as u8;
                        let mut i: i32 = 0;
                        loop {
                            if !(i < (*hdr).num_operating_points as i32) {
                                current_block = 0;
                                break;
                            }
                            let op: *mut Dav1dSequenceHeaderOperatingPoint =
                                &raw mut *((*hdr).operating_points).as_mut_ptr().offset(i as isize)
                                    as *mut Dav1dSequenceHeaderOperatingPoint;
                            (*op).idc = dav1d_get_bits(gb, 12) as u16;
                            if (*op).idc as i32 != 0
                                && ((*op).idc as i32 & 0xff == 0 || (*op).idc as i32 & 0xf00 == 0)
                            {
                                current_block = 1;
                                break;
                            }
                            (*op).major_level =
                                (2 as u32).wrapping_add(dav1d_get_bits(gb, 3)) as u8;
                            (*op).minor_level = dav1d_get_bits(gb, 2) as u8;
                            if (*op).major_level as i32 > 3 {
                                (*op).tier = dav1d_get_bit(gb) as u8;
                            }
                            if (*hdr).decoder_model_info_present != 0 {
                                (*op).decoder_model_param_present = dav1d_get_bit(gb) as u8;
                                if (*op).decoder_model_param_present != 0 {
                                    let opi: *mut Dav1dSequenceHeaderOperatingParameterInfo =
                                        &raw mut *((*hdr).operating_parameter_info)
                                            .as_mut_ptr()
                                            .offset(i as isize)
                                            as *mut Dav1dSequenceHeaderOperatingParameterInfo;
                                    (*opi).decoder_buffer_delay = dav1d_get_bits(
                                        gb,
                                        (*hdr).encoder_decoder_buffer_delay_length as i32,
                                    )
                                        as u32;
                                    (*opi).encoder_buffer_delay = dav1d_get_bits(
                                        gb,
                                        (*hdr).encoder_decoder_buffer_delay_length as i32,
                                    )
                                        as u32;
                                    (*opi).low_delay_mode = dav1d_get_bit(gb) as u8;
                                }
                            }
                            if (*hdr).display_model_info_present != 0 {
                                (*op).display_model_param_present = dav1d_get_bit(gb) as u8;
                            }
                            (*op).initial_display_delay =
                                (if (*op).display_model_param_present as i32 != 0 {
                                    (dav1d_get_bits(gb, 4 as i32)).wrapping_add(1 as u32)
                                } else {
                                    10 as u32
                                }) as u8;
                            i += 1;
                        }
                    }
                }
            }
            match current_block {
                1 => {}
                _ => {
                    (*hdr).width_n_bits =
                        (dav1d_get_bits(gb, 4 as i32)).wrapping_add(1 as u32) as u8;
                    (*hdr).height_n_bits =
                        (dav1d_get_bits(gb, 4 as i32)).wrapping_add(1 as u32) as u8;
                    (*hdr).max_width = (dav1d_get_bits(gb, (*hdr).width_n_bits as i32))
                        .wrapping_add(1 as u32) as i32;
                    (*hdr).max_height = (dav1d_get_bits(gb, (*hdr).height_n_bits as i32))
                        .wrapping_add(1 as u32) as i32;
                    if (*hdr).reduced_still_picture_header == 0 {
                        (*hdr).frame_id_numbers_present = dav1d_get_bit(gb) as u8;
                        if (*hdr).frame_id_numbers_present != 0 {
                            (*hdr).delta_frame_id_n_bits =
                                (dav1d_get_bits(gb, 4)).wrapping_add(2 as u32) as u8;
                            (*hdr).frame_id_n_bits = (dav1d_get_bits(gb, 3))
                                .wrapping_add((*hdr).delta_frame_id_n_bits as u32)
                                .wrapping_add(1 as u32)
                                as u8;
                        }
                    }
                    (*hdr).sb128 = dav1d_get_bit(gb) as u8;
                    (*hdr).filter_intra = dav1d_get_bit(gb) as u8;
                    (*hdr).intra_edge_filter = dav1d_get_bit(gb) as u8;
                    if (*hdr).reduced_still_picture_header != 0 {
                        (*hdr).screen_content_tools = DAV1D_ADAPTIVE;
                        (*hdr).force_integer_mv = DAV1D_ADAPTIVE;
                    } else {
                        (*hdr).inter_intra = dav1d_get_bit(gb) as u8;
                        (*hdr).masked_compound = dav1d_get_bit(gb) as u8;
                        (*hdr).warped_motion = dav1d_get_bit(gb) as u8;
                        (*hdr).dual_filter = dav1d_get_bit(gb) as u8;
                        (*hdr).order_hint = dav1d_get_bit(gb) as u8;
                        if (*hdr).order_hint != 0 {
                            (*hdr).jnt_comp = dav1d_get_bit(gb) as u8;
                            (*hdr).ref_frame_mvs = dav1d_get_bit(gb) as u8;
                        }
                        (*hdr).screen_content_tools = (if dav1d_get_bit(gb) != 0 {
                            DAV1D_ADAPTIVE as i32 as u32
                        } else {
                            dav1d_get_bit(gb)
                        })
                            as Dav1dAdaptiveBoolean;
                        (*hdr).force_integer_mv = (if (*hdr).screen_content_tools as u32 != 0 {
                            if dav1d_get_bit(gb) != 0 {
                                DAV1D_ADAPTIVE as i32 as u32
                            } else {
                                dav1d_get_bit(gb)
                            }
                        } else {
                            2 as u32
                        })
                            as Dav1dAdaptiveBoolean;
                        if (*hdr).order_hint != 0 {
                            (*hdr).order_hint_n_bits =
                                (dav1d_get_bits(gb, 3)).wrapping_add(1 as u32) as u8;
                        }
                    }
                    (*hdr).super_res = dav1d_get_bit(gb) as u8;
                    (*hdr).cdef = dav1d_get_bit(gb) as u8;
                    (*hdr).restoration = dav1d_get_bit(gb) as u8;
                    (*hdr).hbd = dav1d_get_bit(gb) as u8;
                    if (*hdr).profile as i32 == 2 && (*hdr).hbd as i32 != 0 {
                        (*hdr).hbd =
                            ((*hdr).hbd as u32).wrapping_add(dav1d_get_bit(gb)) as u8 as u8;
                    }
                    if (*hdr).profile as i32 != 1 {
                        (*hdr).monochrome = dav1d_get_bit(gb) as u8;
                    }
                    (*hdr).color_description_present = dav1d_get_bit(gb) as u8;
                    if (*hdr).color_description_present != 0 {
                        (*hdr).pri = dav1d_get_bits(gb, 8) as Dav1dColorPrimaries;
                        (*hdr).trc = dav1d_get_bits(gb, 8) as Dav1dTransferCharacteristics;
                        (*hdr).mtrx = dav1d_get_bits(gb, 8) as Dav1dMatrixCoefficients;
                    } else {
                        (*hdr).pri = DAV1D_COLOR_PRI_UNKNOWN;
                        (*hdr).trc = DAV1D_TRC_UNKNOWN;
                        (*hdr).mtrx = DAV1D_MC_UNKNOWN;
                    }
                    if (*hdr).monochrome != 0 {
                        (*hdr).color_range = dav1d_get_bit(gb) as u8;
                        (*hdr).layout = DAV1D_PIXEL_LAYOUT_I400;
                        (*hdr).ss_ver = 1 as u8;
                        (*hdr).ss_hor = (*hdr).ss_ver;
                        (*hdr).chr = DAV1D_CHR_UNKNOWN;
                        current_block = 4;
                    } else if (*hdr).pri as u32 == DAV1D_COLOR_PRI_BT709 as i32 as u32
                        && (*hdr).trc as u32 == DAV1D_TRC_SRGB as i32 as u32
                        && (*hdr).mtrx as u32 == DAV1D_MC_IDENTITY as i32 as u32
                    {
                        (*hdr).layout = DAV1D_PIXEL_LAYOUT_I444;
                        (*hdr).color_range = 1 as u8;
                        if (*hdr).profile as i32 != 1
                            && !((*hdr).profile as i32 == 2 && (*hdr).hbd as i32 == 2)
                        {
                            current_block = 1;
                        } else {
                            current_block = 4;
                        }
                    } else {
                        (*hdr).color_range = dav1d_get_bit(gb) as u8;
                        match (*hdr).profile as i32 {
                            0 => {
                                (*hdr).layout = DAV1D_PIXEL_LAYOUT_I420;
                                (*hdr).ss_ver = 1 as u8;
                                (*hdr).ss_hor = (*hdr).ss_ver;
                            }
                            1 => {
                                (*hdr).layout = DAV1D_PIXEL_LAYOUT_I444;
                            }
                            2 => {
                                if (*hdr).hbd as i32 == 2 {
                                    (*hdr).ss_hor = dav1d_get_bit(gb) as u8;
                                    if (*hdr).ss_hor != 0 {
                                        (*hdr).ss_ver = dav1d_get_bit(gb) as u8;
                                    }
                                } else {
                                    (*hdr).ss_hor = 1 as u8;
                                }
                                (*hdr).layout = (if (*hdr).ss_hor as i32 != 0 {
                                    if (*hdr).ss_ver as i32 != 0 {
                                        DAV1D_PIXEL_LAYOUT_I420 as i32
                                    } else {
                                        DAV1D_PIXEL_LAYOUT_I422 as i32
                                    }
                                } else {
                                    DAV1D_PIXEL_LAYOUT_I444 as i32
                                })
                                    as Dav1dPixelLayout;
                            }
                            _ => {}
                        }
                        (*hdr).chr = (if (*hdr).ss_hor as i32 & (*hdr).ss_ver as i32 != 0 {
                            dav1d_get_bits(gb, 2)
                        } else {
                            DAV1D_CHR_UNKNOWN as i32 as u32
                        }) as Dav1dChromaSamplePosition;
                        current_block = 4;
                    }
                    match current_block {
                        1 => {}
                        _ => {
                            if !(strict_std_compliance != 0
                                && (*hdr).mtrx as u32 == DAV1D_MC_IDENTITY as i32 as u32
                                && (*hdr).layout as u32 != DAV1D_PIXEL_LAYOUT_I444 as i32 as u32)
                            {
                                if (*hdr).monochrome == 0 {
                                    (*hdr).separate_uv_delta_q = dav1d_get_bit(gb) as u8;
                                }
                                (*hdr).film_grain_present = dav1d_get_bit(gb) as u8;
                                return check_trailing_bits(gb, strict_std_compliance);
                            }
                        }
                    }
                }
            }
        }
    }
    return -22;
}
/// Parses the last AV1 sequence header in `ptr` and ignores other OBUs.
///
/// # Safety
/// `out` must be live aligned writable storage. `ptr` must point to `sz`
/// readable bytes.
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_parse_sequence_header"
)]
pub unsafe extern "C" fn dav1d_parse_sequence_header(
    out: *mut Dav1dSequenceHeader,
    ptr: *const u8,
    sz: usize,
) -> i32 {
    if out.is_null() {
        #[cfg(debug_assertions)]
        crate::platform::validation_fail(
            b"out != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"dav1d_parse_sequence_header\0" as *const u8 as *const core::ffi::c_char,
        );
        #[cfg(not(debug_assertions))]
        return -libc::EINVAL;
    }
    if ptr.is_null() {
        #[cfg(debug_assertions)]
        crate::platform::validation_fail(
            b"ptr != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"dav1d_parse_sequence_header\0" as *const u8 as *const core::ffi::c_char,
        );
        #[cfg(not(debug_assertions))]
        return -libc::EINVAL;
    }
    if !(sz > 0 as usize && sz <= (18446744073709551615 as usize).wrapping_div(2 as usize)) {
        #[cfg(debug_assertions)]
        crate::platform::validation_fail(
            b"sz > 0 && sz <= SIZE_MAX / 2\0" as *const u8 as *const core::ffi::c_char,
            b"dav1d_parse_sequence_header\0" as *const u8 as *const core::ffi::c_char,
        );
        #[cfg(not(debug_assertions))]
        return -libc::EINVAL;
    }
    let mut gb: GetBits = GetBits {
        state: 0,
        bits_left: 0,
        error: 0,
        ptr: 0 as *const u8,
        ptr_start: 0 as *const u8,
        ptr_end: 0 as *const u8,
    };
    dav1d_init_get_bits(&raw mut gb, ptr, sz);
    let mut res: i32 = -2;
    loop {
        dav1d_get_bit(&raw mut gb);
        let type_0: Dav1dObuType = dav1d_get_bits(&raw mut gb, 4) as Dav1dObuType;
        let has_extension: i32 = dav1d_get_bit(&raw mut gb) as i32;
        let has_length_field: i32 = dav1d_get_bit(&raw mut gb) as i32;
        dav1d_get_bits(&raw mut gb, 1 + 8 * has_extension);
        let mut obu_end: *const u8 = gb.ptr_end;
        if has_length_field != 0 {
            let len: usize = dav1d_get_uleb128(&raw mut gb) as usize;
            if len > obu_end.offset_from(gb.ptr) as isize as usize {
                return -22;
            }
            obu_end = (gb.ptr).offset(len as isize);
        }
        if type_0 as u32 == DAV1D_OBU_SEQ_HDR as i32 as u32 {
            res = parse_seq_hdr(out, &raw mut gb, 0);
            if res < 0 {
                return res;
            }
            if gb.ptr > obu_end {
                return -22;
            }
            dav1d_bytealign_get_bits(&raw mut gb);
        }
        if gb.error != 0 {
            return -22;
        }
        if !(gb.state == 0 as u64 && gb.bits_left == 0) as i32 as core::ffi::c_long != 0 {
            crate::platform::assertion(
                (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                    *b"dav1d_parse_sequence_header\0",
                ))
                .as_ptr(),
                b"obu.c\0" as *const u8 as *const core::ffi::c_char,
                334,
                b"gb.state == 0 && gb.bits_left == 0\0" as *const u8 as *const core::ffi::c_char,
            );
        } else {
        };
        gb.ptr = obu_end;
        if !(gb.ptr < gb.ptr_end) {
            break;
        }
    }
    return res;
}
unsafe extern "C" fn read_frame_size(c: *mut Dav1dContext, gb: *mut GetBits, use_ref: i32) -> i32 {
    let seqhdr: *const Dav1dSequenceHeader = (*c).seq_hdr;
    let hdr: *mut Dav1dFrameHeader = (*c).frame_hdr;
    if use_ref != 0 {
        let mut i: i32 = 0;
        while i < 7 {
            if dav1d_get_bit(gb) != 0 {
                let ref_0: *const Dav1dThreadPicture = &raw mut (*((*c).refs)
                    .as_mut_ptr()
                    .offset(*((*(*c).frame_hdr).refidx).as_mut_ptr().offset(i as isize) as isize))
                .p;
                if ((*ref_0).p.frame_hdr).is_null() {
                    return -1;
                }
                (*hdr).width[1] = (*(*ref_0).p.frame_hdr).width[1];
                (*hdr).height = (*(*ref_0).p.frame_hdr).height;
                (*hdr).render_width = (*(*ref_0).p.frame_hdr).render_width;
                (*hdr).render_height = (*(*ref_0).p.frame_hdr).render_height;
                (*hdr).super_res.enabled =
                    ((*seqhdr).super_res as i32 != 0 && dav1d_get_bit(gb) != 0) as i32 as u8;
                if (*hdr).super_res.enabled != 0 {
                    (*hdr).super_res.width_scale_denominator =
                        (9 as u32).wrapping_add(dav1d_get_bits(gb, 3)) as u8;
                    let d: i32 = (*hdr).super_res.width_scale_denominator as i32;
                    (*hdr).width[0] = imax(
                        ((*hdr).width[1] * 8 + (d >> 1)) / d,
                        imin(16, (*hdr).width[1]),
                    );
                } else {
                    (*hdr).super_res.width_scale_denominator = 8 as u8;
                    (*hdr).width[0] = (*hdr).width[1];
                }
                return 0;
            }
            i += 1;
        }
    }
    if (*hdr).frame_size_override != 0 {
        (*hdr).width[1] =
            (dav1d_get_bits(gb, (*seqhdr).width_n_bits as i32)).wrapping_add(1 as u32) as i32;
        (*hdr).height =
            (dav1d_get_bits(gb, (*seqhdr).height_n_bits as i32)).wrapping_add(1 as u32) as i32;
    } else {
        (*hdr).width[1] = (*seqhdr).max_width;
        (*hdr).height = (*seqhdr).max_height;
    }
    (*hdr).super_res.enabled =
        ((*seqhdr).super_res as i32 != 0 && dav1d_get_bit(gb) != 0) as i32 as u8;
    if (*hdr).super_res.enabled != 0 {
        (*hdr).super_res.width_scale_denominator =
            (9 as u32).wrapping_add(dav1d_get_bits(gb, 3)) as u8;
        let d_0: i32 = (*hdr).super_res.width_scale_denominator as i32;
        (*hdr).width[0] = imax(
            ((*hdr).width[1] * 8 + (d_0 >> 1)) / d_0,
            imin(16, (*hdr).width[1]),
        );
    } else {
        (*hdr).super_res.width_scale_denominator = 8 as u8;
        (*hdr).width[0] = (*hdr).width[1];
    }
    (*hdr).have_render_size = dav1d_get_bit(gb) as u8;
    if (*hdr).have_render_size != 0 {
        (*hdr).render_width = (dav1d_get_bits(gb, 16 as i32)).wrapping_add(1 as u32) as i32;
        (*hdr).render_height = (dav1d_get_bits(gb, 16 as i32)).wrapping_add(1 as u32) as i32;
    } else {
        (*hdr).render_width = (*hdr).width[1];
        (*hdr).render_height = (*hdr).height;
    }
    return 0;
}
#[inline]
unsafe extern "C" fn tile_log2(sz: i32, tgt: i32) -> i32 {
    let mut k: i32 = 0;
    k = 0;
    while sz << k < tgt {
        k += 1;
    }
    return k;
}
static default_mode_ref_deltas: Dav1dLoopfilterModeRefDeltas = {
    let init = Dav1dLoopfilterModeRefDeltas {
        mode_delta: [0, 0],
        ref_delta: [1, 0, 0, 0, -1, 0, -1, -1],
    };
    init
};
unsafe extern "C" fn parse_frame_hdr(c: *mut Dav1dContext, gb: *mut GetBits) -> i32 {
    let mut sbsz_min1: i32 = 0;
    let mut sbsz_log2: i32 = 0;
    let mut sbw: i32 = 0;
    let mut sbh: i32 = 0;
    let mut max_tile_width_sb: i32 = 0;
    let mut max_tile_area_sb: i32 = 0;
    let mut min_log2_tiles: i32 = 0;
    let mut delta_lossless: i32 = 0;
    let mut current_block: u64;
    let seqhdr: *const Dav1dSequenceHeader = (*c).seq_hdr;
    let hdr: *mut Dav1dFrameHeader = (*c).frame_hdr;
    if (*seqhdr).reduced_still_picture_header == 0 {
        (*hdr).show_existing_frame = dav1d_get_bit(gb) as u8;
    }
    if (*hdr).show_existing_frame != 0 {
        (*hdr).existing_frame_idx = dav1d_get_bits(gb, 3) as u8;
        if (*seqhdr).decoder_model_info_present as i32 != 0 && (*seqhdr).equal_picture_interval == 0
        {
            (*hdr).frame_presentation_delay =
                dav1d_get_bits(gb, (*seqhdr).frame_presentation_delay_length as i32) as u32;
        }
        if (*seqhdr).frame_id_numbers_present != 0 {
            (*hdr).frame_id = dav1d_get_bits(gb, (*seqhdr).frame_id_n_bits as i32) as u32;
            let ref_frame_hdr: *mut Dav1dFrameHeader =
                (*c).refs[(*hdr).existing_frame_idx as usize].p.p.frame_hdr;
            if ref_frame_hdr.is_null() || (*ref_frame_hdr).frame_id != (*hdr).frame_id {
                current_block = 5;
            } else {
                current_block = 6;
            }
        } else {
            current_block = 6;
        }
        match current_block {
            5 => {}
            _ => return 0,
        }
    } else {
        if (*seqhdr).reduced_still_picture_header != 0 {
            (*hdr).frame_type = DAV1D_FRAME_TYPE_KEY;
            (*hdr).show_frame = 1 as u8;
        } else {
            (*hdr).frame_type = dav1d_get_bits(gb, 2) as Dav1dFrameType;
            (*hdr).show_frame = dav1d_get_bit(gb) as u8;
        }
        if (*hdr).show_frame != 0 {
            if (*seqhdr).decoder_model_info_present as i32 != 0
                && (*seqhdr).equal_picture_interval == 0
            {
                (*hdr).frame_presentation_delay =
                    dav1d_get_bits(gb, (*seqhdr).frame_presentation_delay_length as i32) as u32;
            }
            (*hdr).showable_frame =
                ((*hdr).frame_type as u32 != DAV1D_FRAME_TYPE_KEY as i32 as u32) as i32 as u8;
        } else {
            (*hdr).showable_frame = dav1d_get_bit(gb) as u8;
        }
        (*hdr).error_resilient_mode = ((*hdr).frame_type as u32
            == DAV1D_FRAME_TYPE_KEY as i32 as u32
            && (*hdr).show_frame as i32 != 0
            || (*hdr).frame_type as u32 == DAV1D_FRAME_TYPE_SWITCH as i32 as u32
            || (*seqhdr).reduced_still_picture_header as i32 != 0
            || dav1d_get_bit(gb) != 0) as i32 as u8;
        (*hdr).disable_cdf_update = dav1d_get_bit(gb) as u8;
        (*hdr).allow_screen_content_tools =
            (if (*seqhdr).screen_content_tools as u32 == DAV1D_ADAPTIVE as i32 as u32 {
                dav1d_get_bit(gb)
            } else {
                (*seqhdr).screen_content_tools as u32
            }) as u8;
        if (*hdr).allow_screen_content_tools != 0 {
            (*hdr).force_integer_mv =
                (if (*seqhdr).force_integer_mv as u32 == DAV1D_ADAPTIVE as i32 as u32 {
                    dav1d_get_bit(gb)
                } else {
                    (*seqhdr).force_integer_mv as u32
                }) as u8;
        }
        if (*hdr).frame_type as u32 & 1 as u32 == 0 {
            (*hdr).force_integer_mv = 1 as u8;
        }
        if (*seqhdr).frame_id_numbers_present != 0 {
            (*hdr).frame_id = dav1d_get_bits(gb, (*seqhdr).frame_id_n_bits as i32) as u32;
        }
        if (*seqhdr).reduced_still_picture_header == 0 {
            (*hdr).frame_size_override =
                (if (*hdr).frame_type as u32 == DAV1D_FRAME_TYPE_SWITCH as i32 as u32 {
                    1 as u32
                } else {
                    dav1d_get_bit(gb)
                }) as u8;
        }
        if (*seqhdr).order_hint != 0 {
            (*hdr).frame_offset = dav1d_get_bits(gb, (*seqhdr).order_hint_n_bits as i32) as u8;
        }
        (*hdr).primary_ref_frame =
            (if (*hdr).error_resilient_mode == 0 && (*hdr).frame_type as u32 & 1 as u32 != 0 {
                dav1d_get_bits(gb, 3)
            } else {
                DAV1D_PRIMARY_REF_NONE as u32
            }) as u8;
        if (*seqhdr).decoder_model_info_present != 0 {
            (*hdr).buffer_removal_time_present = dav1d_get_bit(gb) as u8;
            if (*hdr).buffer_removal_time_present != 0 {
                let mut i: i32 = 0;
                while i < (*(*c).seq_hdr).num_operating_points as i32 {
                    let seqop: *const Dav1dSequenceHeaderOperatingPoint =
                        &*((*seqhdr).operating_points).as_ptr().offset(i as isize)
                            as *const Dav1dSequenceHeaderOperatingPoint;
                    let op: *mut Dav1dFrameHeaderOperatingPoint =
                        &raw mut *((*hdr).operating_points).as_mut_ptr().offset(i as isize)
                            as *mut Dav1dFrameHeaderOperatingPoint;
                    if (*seqop).decoder_model_param_present != 0 {
                        let in_temporal_layer: i32 =
                            (*seqop).idc as i32 >> (*hdr).temporal_id as i32 & 1;
                        let in_spatial_layer: i32 =
                            (*seqop).idc as i32 >> (*hdr).spatial_id as i32 + 8 & 1;
                        if (*seqop).idc == 0 || in_temporal_layer != 0 && in_spatial_layer != 0 {
                            (*op).buffer_removal_time =
                                dav1d_get_bits(gb, (*seqhdr).buffer_removal_delay_length as i32)
                                    as u32;
                        }
                    }
                    i += 1;
                }
            }
        }
        if (*hdr).frame_type as u32 & 1 as u32 == 0 {
            (*hdr).refresh_frame_flags = (if (*hdr).frame_type as u32
                == DAV1D_FRAME_TYPE_KEY as i32 as u32
                && (*hdr).show_frame as i32 != 0
            {
                0xff as u32
            } else {
                dav1d_get_bits(gb, 8)
            }) as u8;
            if (*hdr).refresh_frame_flags as i32 != 0xff
                && (*hdr).error_resilient_mode as i32 != 0
                && (*seqhdr).order_hint as i32 != 0
            {
                let mut i_0: i32 = 0;
                while i_0 < 8 {
                    dav1d_get_bits(gb, (*seqhdr).order_hint_n_bits as i32);
                    i_0 += 1;
                }
            }
            if (*c).strict_std_compliance != 0
                && (*hdr).frame_type as u32 == DAV1D_FRAME_TYPE_INTRA as i32 as u32
                && (*hdr).refresh_frame_flags as i32 == 0xff
            {
                current_block = 5;
            } else if read_frame_size(c, gb, 0) < 0 {
                current_block = 5;
            } else {
                if (*hdr).allow_screen_content_tools as i32 != 0 && (*hdr).super_res.enabled == 0 {
                    (*hdr).allow_intrabc = dav1d_get_bit(gb) as u8;
                }
                current_block = 7;
            }
        } else {
            (*hdr).refresh_frame_flags =
                (if (*hdr).frame_type as u32 == DAV1D_FRAME_TYPE_SWITCH as i32 as u32 {
                    0xff as u32
                } else {
                    dav1d_get_bits(gb, 8)
                }) as u8;
            if (*hdr).error_resilient_mode as i32 != 0 && (*seqhdr).order_hint as i32 != 0 {
                let mut i_1: i32 = 0;
                while i_1 < 8 {
                    dav1d_get_bits(gb, (*seqhdr).order_hint_n_bits as i32);
                    i_1 += 1;
                }
            }
            if (*seqhdr).order_hint != 0 {
                (*hdr).frame_ref_short_signaling = dav1d_get_bit(gb) as u8;
                if (*hdr).frame_ref_short_signaling != 0 {
                    (*hdr).refidx[0] = dav1d_get_bits(gb, 3) as i8;
                    (*hdr).refidx[2] = -1 as i8;
                    (*hdr).refidx[1] = (*hdr).refidx[2];
                    (*hdr).refidx[3] = dav1d_get_bits(gb, 3) as i8;
                    let mut frame_offset_mem: [i32; 9] = [0; 9];
                    let frame_offset: *mut i32 =
                        &raw mut *frame_offset_mem.as_mut_ptr().offset(1) as *mut i32;
                    let mut earliest_ref: i32 = -1;
                    let mut i_2: i32 = 0;
                    let mut earliest_offset: i32 = i32::MAX;
                    loop {
                        if !(i_2 < 8) {
                            current_block = 8;
                            break;
                        }
                        let refhdr: *const Dav1dFrameHeader = (*c).refs[i_2 as usize].p.p.frame_hdr;
                        if refhdr.is_null() {
                            current_block = 5;
                            break;
                        }
                        let diff: i32 = get_poc_diff(
                            (*seqhdr).order_hint_n_bits as i32,
                            (*refhdr).frame_offset as i32,
                            (*hdr).frame_offset as i32,
                        ) as i32;
                        *frame_offset.offset(i_2 as isize) = diff;
                        if diff < earliest_offset {
                            earliest_offset = diff;
                            earliest_ref = i_2;
                        }
                        i_2 += 1;
                    }
                    match current_block {
                        5 => {}
                        _ => {
                            *frame_offset.offset((*hdr).refidx[0] as isize) = i32::MIN;
                            *frame_offset.offset((*hdr).refidx[3] as isize) = i32::MIN;
                            if !(earliest_ref >= 0) as i32 as core::ffi::c_long != 0 {
                                crate::platform::assertion(
                                    (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                                        *b"parse_frame_hdr\0",
                                    ))
                                    .as_ptr(),
                                    b"obu.c\0" as *const u8 as *const core::ffi::c_char,
                                    543,
                                    b"earliest_ref >= 0\0" as *const u8 as *const core::ffi::c_char,
                                );
                            } else {
                            };
                            let mut refidx: i32 = -1;
                            let mut i_3: i32 = 0;
                            let mut latest_offset: i32 = 0;
                            while i_3 < 8 {
                                let hint: i32 = *frame_offset.offset(i_3 as isize);
                                if hint >= latest_offset {
                                    latest_offset = hint;
                                    refidx = i_3;
                                }
                                i_3 += 1;
                            }
                            *frame_offset.offset(refidx as isize) = i32::MIN;
                            (*hdr).refidx[6] = refidx as i8;
                            let mut i_4: i32 = 4;
                            while i_4 < 6 {
                                let mut earliest_offset_0: u32 = (u8::MAX as i32) as u32;
                                refidx = -1;
                                let mut j: i32 = 0;
                                while j < 8 {
                                    let hint_0: u32 = *frame_offset.offset(j as isize) as u32;
                                    if hint_0 < earliest_offset_0 {
                                        earliest_offset_0 = hint_0;
                                        refidx = j;
                                    }
                                    j += 1;
                                }
                                *frame_offset.offset(refidx as isize) = i32::MIN;
                                (*hdr).refidx[i_4 as usize] = refidx as i8;
                                i_4 += 1;
                            }
                            let mut i_5: i32 = 1;
                            while i_5 < 7 {
                                refidx = (*hdr).refidx[i_5 as usize] as i32;
                                if refidx < 0 {
                                    let mut latest_offset_0: u32 = !(u8::MAX as i32) as u32;
                                    let mut j_0: i32 = 0;
                                    while j_0 < 8 {
                                        let hint_1: u32 = *frame_offset.offset(j_0 as isize) as u32;
                                        if hint_1 >= latest_offset_0 {
                                            latest_offset_0 = hint_1;
                                            refidx = j_0;
                                        }
                                        j_0 += 1;
                                    }
                                    *frame_offset.offset(refidx as isize) = i32::MIN;
                                    (*hdr).refidx[i_5 as usize] =
                                        (if refidx >= 0 { refidx } else { earliest_ref }) as i8;
                                }
                                i_5 += 1;
                            }
                            current_block = 9;
                        }
                    }
                } else {
                    current_block = 9;
                }
            } else {
                current_block = 9;
            }
            match current_block {
                5 => {}
                _ => {
                    let mut i_6: i32 = 0;
                    loop {
                        if !(i_6 < 7) {
                            current_block = 10;
                            break;
                        }
                        if (*hdr).frame_ref_short_signaling == 0 {
                            (*hdr).refidx[i_6 as usize] = dav1d_get_bits(gb, 3) as i8;
                        }
                        if (*seqhdr).frame_id_numbers_present != 0 {
                            let delta_ref_frame_id: u32 =
                                (dav1d_get_bits(gb, (*seqhdr).delta_frame_id_n_bits as i32) as u32)
                                    .wrapping_add(1 as u32);
                            let ref_frame_id: u32 = ((*hdr).frame_id as u32)
                                .wrapping_add((1 << (*seqhdr).frame_id_n_bits as i32) as u32)
                                .wrapping_sub(delta_ref_frame_id)
                                & ((1 << (*seqhdr).frame_id_n_bits as i32) - 1) as u32;
                            let ref_frame_hdr_0: *mut Dav1dFrameHeader = (*c).refs
                                [(*hdr).refidx[i_6 as usize] as usize]
                                .p
                                .p
                                .frame_hdr;
                            if ref_frame_hdr_0.is_null()
                                || (*ref_frame_hdr_0).frame_id != ref_frame_id as u32
                            {
                                current_block = 5;
                                break;
                            }
                        }
                        i_6 += 1;
                    }
                    match current_block {
                        5 => {}
                        _ => {
                            let use_ref: i32 = ((*hdr).error_resilient_mode == 0
                                && (*hdr).frame_size_override as i32 != 0)
                                as i32;
                            if read_frame_size(c, gb, use_ref) < 0 {
                                current_block = 5;
                            } else {
                                if (*hdr).force_integer_mv == 0 {
                                    (*hdr).hp = dav1d_get_bit(gb) as u8;
                                }
                                (*hdr).subpel_filter_mode = (if dav1d_get_bit(gb) != 0 {
                                    DAV1D_FILTER_SWITCHABLE as i32 as u32
                                } else {
                                    dav1d_get_bits(gb, 2)
                                })
                                    as Dav1dFilterMode;
                                (*hdr).switchable_motion_mode = dav1d_get_bit(gb) as u8;
                                if (*hdr).error_resilient_mode == 0
                                    && (*seqhdr).ref_frame_mvs as i32 != 0
                                    && (*seqhdr).order_hint as i32 != 0
                                    && (*hdr).frame_type as u32 & 1 as u32 != 0
                                {
                                    (*hdr).use_ref_frame_mvs = dav1d_get_bit(gb) as u8;
                                }
                                current_block = 7;
                            }
                        }
                    }
                }
            }
        }
        match current_block {
            5 => {}
            _ => {
                if (*seqhdr).reduced_still_picture_header == 0 && (*hdr).disable_cdf_update == 0 {
                    (*hdr).refresh_context = (dav1d_get_bit(gb) == 0) as i32 as u8;
                }
                (*hdr).tiling.uniform = dav1d_get_bit(gb) as u8;
                sbsz_min1 = (64 << (*seqhdr).sb128 as i32) - 1;
                sbsz_log2 = 6 + (*seqhdr).sb128 as i32;
                sbw = (*hdr).width[0] + sbsz_min1 >> sbsz_log2;
                sbh = (*hdr).height + sbsz_min1 >> sbsz_log2;
                max_tile_width_sb = 4096 >> sbsz_log2;
                max_tile_area_sb = 4096 * 2304 >> 2 * sbsz_log2;
                (*hdr).tiling.min_log2_cols = tile_log2(max_tile_width_sb, sbw) as u8;
                (*hdr).tiling.max_log2_cols = tile_log2(1, imin(sbw, DAV1D_MAX_TILE_COLS)) as u8;
                (*hdr).tiling.max_log2_rows = tile_log2(1, imin(sbh, DAV1D_MAX_TILE_ROWS)) as u8;
                min_log2_tiles = imax(
                    tile_log2(max_tile_area_sb, sbw * sbh),
                    (*hdr).tiling.min_log2_cols as i32,
                ) as i32;
                if (*hdr).tiling.uniform != 0 {
                    (*hdr).tiling.log2_cols = (*hdr).tiling.min_log2_cols;
                    while ((*hdr).tiling.log2_cols as i32) < (*hdr).tiling.max_log2_cols as i32
                        && dav1d_get_bit(gb) != 0
                    {
                        (*hdr).tiling.log2_cols = ((*hdr).tiling.log2_cols).wrapping_add(1);
                    }
                    let tile_w: i32 = 1 + (sbw - 1 >> (*hdr).tiling.log2_cols as i32);
                    (*hdr).tiling.cols = 0 as u8;
                    let mut sbx: i32 = 0;
                    while sbx < sbw {
                        (*hdr).tiling.col_start_sb[(*hdr).tiling.cols as usize] = sbx as u16;
                        sbx += tile_w;
                        (*hdr).tiling.cols = ((*hdr).tiling.cols).wrapping_add(1);
                    }
                    (*hdr).tiling.min_log2_rows =
                        imax(min_log2_tiles - (*hdr).tiling.log2_cols as i32, 0) as u8;
                    (*hdr).tiling.log2_rows = (*hdr).tiling.min_log2_rows;
                    while ((*hdr).tiling.log2_rows as i32) < (*hdr).tiling.max_log2_rows as i32
                        && dav1d_get_bit(gb) != 0
                    {
                        (*hdr).tiling.log2_rows = ((*hdr).tiling.log2_rows).wrapping_add(1);
                    }
                    let tile_h: i32 = 1 + (sbh - 1 >> (*hdr).tiling.log2_rows as i32);
                    (*hdr).tiling.rows = 0 as u8;
                    let mut sby: i32 = 0;
                    while sby < sbh {
                        (*hdr).tiling.row_start_sb[(*hdr).tiling.rows as usize] = sby as u16;
                        sby += tile_h;
                        (*hdr).tiling.rows = ((*hdr).tiling.rows).wrapping_add(1);
                    }
                } else {
                    (*hdr).tiling.cols = 0 as u8;
                    let mut widest_tile: i32 = 0;
                    let mut max_tile_area_sb_0: i32 = sbw * sbh;
                    let mut sbx_0: i32 = 0;
                    while sbx_0 < sbw && ((*hdr).tiling.cols as i32) < DAV1D_MAX_TILE_COLS {
                        let tile_width_sb: i32 = imin(sbw - sbx_0, max_tile_width_sb) as i32;
                        let tile_w_0: i32 = (if tile_width_sb > 1 {
                            (1 as u32).wrapping_add(dav1d_get_uniform(gb, tile_width_sb as u32))
                        } else {
                            1 as u32
                        }) as i32;
                        (*hdr).tiling.col_start_sb[(*hdr).tiling.cols as usize] = sbx_0 as u16;
                        sbx_0 += tile_w_0;
                        widest_tile = imax(widest_tile, tile_w_0);
                        (*hdr).tiling.cols = ((*hdr).tiling.cols).wrapping_add(1);
                    }
                    (*hdr).tiling.log2_cols = tile_log2(1, (*hdr).tiling.cols as i32) as u8;
                    if min_log2_tiles != 0 {
                        max_tile_area_sb_0 >>= min_log2_tiles + 1;
                    }
                    let max_tile_height_sb: i32 = imax(max_tile_area_sb_0 / widest_tile, 1) as i32;
                    (*hdr).tiling.rows = 0 as u8;
                    let mut sby_0: i32 = 0;
                    while sby_0 < sbh && ((*hdr).tiling.rows as i32) < DAV1D_MAX_TILE_ROWS {
                        let tile_height_sb: i32 = imin(sbh - sby_0, max_tile_height_sb) as i32;
                        let tile_h_0: i32 = (if tile_height_sb > 1 {
                            (1 as u32).wrapping_add(dav1d_get_uniform(gb, tile_height_sb as u32))
                        } else {
                            1 as u32
                        }) as i32;
                        (*hdr).tiling.row_start_sb[(*hdr).tiling.rows as usize] = sby_0 as u16;
                        sby_0 += tile_h_0;
                        (*hdr).tiling.rows = ((*hdr).tiling.rows).wrapping_add(1);
                    }
                    (*hdr).tiling.log2_rows = tile_log2(1, (*hdr).tiling.rows as i32) as u8;
                }
                (*hdr).tiling.col_start_sb[(*hdr).tiling.cols as usize] = sbw as u16;
                (*hdr).tiling.row_start_sb[(*hdr).tiling.rows as usize] = sbh as u16;
                if (*hdr).tiling.log2_cols as i32 != 0 || (*hdr).tiling.log2_rows as i32 != 0 {
                    (*hdr).tiling.update = dav1d_get_bits(
                        gb,
                        (*hdr).tiling.log2_cols as i32 + (*hdr).tiling.log2_rows as i32,
                    ) as u16;
                    if (*hdr).tiling.update as i32
                        >= (*hdr).tiling.cols as i32 * (*hdr).tiling.rows as i32
                    {
                        current_block = 5;
                    } else {
                        (*hdr).tiling.n_bytes =
                            (dav1d_get_bits(gb, 2)).wrapping_add(1 as u32) as u8;
                        current_block = 11;
                    }
                } else {
                    current_block = 11;
                }
                match current_block {
                    5 => {}
                    _ => {
                        (*hdr).quant.yac = dav1d_get_bits(gb, 8) as u8;
                        if dav1d_get_bit(gb) != 0 {
                            (*hdr).quant.ydc_delta = dav1d_get_sbits(gb, 7) as i8;
                        }
                        if (*seqhdr).monochrome == 0 {
                            let diff_uv_delta: i32 = (if (*seqhdr).separate_uv_delta_q as i32 != 0 {
                                dav1d_get_bit(gb)
                            } else {
                                0 as u32
                            }) as i32;
                            if dav1d_get_bit(gb) != 0 {
                                (*hdr).quant.udc_delta = dav1d_get_sbits(gb, 7) as i8;
                            }
                            if dav1d_get_bit(gb) != 0 {
                                (*hdr).quant.uac_delta = dav1d_get_sbits(gb, 7) as i8;
                            }
                            if diff_uv_delta != 0 {
                                if dav1d_get_bit(gb) != 0 {
                                    (*hdr).quant.vdc_delta = dav1d_get_sbits(gb, 7) as i8;
                                }
                                if dav1d_get_bit(gb) != 0 {
                                    (*hdr).quant.vac_delta = dav1d_get_sbits(gb, 7) as i8;
                                }
                            } else {
                                (*hdr).quant.vdc_delta = (*hdr).quant.udc_delta;
                                (*hdr).quant.vac_delta = (*hdr).quant.uac_delta;
                            }
                        }
                        (*hdr).quant.qm = dav1d_get_bit(gb) as u8;
                        if (*hdr).quant.qm != 0 {
                            (*hdr).quant.qm_y = dav1d_get_bits(gb, 4) as u8;
                            (*hdr).quant.qm_u = dav1d_get_bits(gb, 4) as u8;
                            (*hdr).quant.qm_v = (if (*seqhdr).separate_uv_delta_q as i32 != 0 {
                                dav1d_get_bits(gb, 4)
                            } else {
                                (*hdr).quant.qm_u as u32
                            }) as u8;
                        }
                        (*hdr).segmentation.enabled = dav1d_get_bit(gb) as u8;
                        if (*hdr).segmentation.enabled != 0 {
                            if (*hdr).primary_ref_frame as i32 == DAV1D_PRIMARY_REF_NONE {
                                (*hdr).segmentation.update_map = 1 as u8;
                                (*hdr).segmentation.update_data = 1 as u8;
                            } else {
                                (*hdr).segmentation.update_map = dav1d_get_bit(gb) as u8;
                                if (*hdr).segmentation.update_map != 0 {
                                    (*hdr).segmentation.temporal = dav1d_get_bit(gb) as u8;
                                }
                                (*hdr).segmentation.update_data = dav1d_get_bit(gb) as u8;
                            }
                            if (*hdr).segmentation.update_data != 0 {
                                (*hdr).segmentation.seg_data.last_active_segid = -1 as i8;
                                let mut i_7: i32 = 0;
                                while i_7 < DAV1D_MAX_SEGMENTS {
                                    let seg: *mut Dav1dSegmentationData =
                                        &raw mut *((*hdr).segmentation.seg_data.d)
                                            .as_mut_ptr()
                                            .offset(i_7 as isize)
                                            as *mut Dav1dSegmentationData;
                                    if dav1d_get_bit(gb) != 0 {
                                        (*seg).delta_q = dav1d_get_sbits(gb, 9) as i16;
                                        (*hdr).segmentation.seg_data.last_active_segid = i_7 as i8;
                                    }
                                    if dav1d_get_bit(gb) != 0 {
                                        (*seg).delta_lf_y_v = dav1d_get_sbits(gb, 7) as i8;
                                        (*hdr).segmentation.seg_data.last_active_segid = i_7 as i8;
                                    }
                                    if dav1d_get_bit(gb) != 0 {
                                        (*seg).delta_lf_y_h = dav1d_get_sbits(gb, 7) as i8;
                                        (*hdr).segmentation.seg_data.last_active_segid = i_7 as i8;
                                    }
                                    if dav1d_get_bit(gb) != 0 {
                                        (*seg).delta_lf_u = dav1d_get_sbits(gb, 7) as i8;
                                        (*hdr).segmentation.seg_data.last_active_segid = i_7 as i8;
                                    }
                                    if dav1d_get_bit(gb) != 0 {
                                        (*seg).delta_lf_v = dav1d_get_sbits(gb, 7) as i8;
                                        (*hdr).segmentation.seg_data.last_active_segid = i_7 as i8;
                                    }
                                    if dav1d_get_bit(gb) != 0 {
                                        (*seg).ref_0 = dav1d_get_bits(gb, 3) as i8;
                                        (*hdr).segmentation.seg_data.last_active_segid = i_7 as i8;
                                        (*hdr).segmentation.seg_data.preskip = 1 as u8;
                                    } else {
                                        (*seg).ref_0 = -1 as i8;
                                    }
                                    (*seg).skip = dav1d_get_bit(gb) as u8;
                                    if (*seg).skip != 0 {
                                        (*hdr).segmentation.seg_data.last_active_segid = i_7 as i8;
                                        (*hdr).segmentation.seg_data.preskip = 1 as u8;
                                    }
                                    (*seg).globalmv = dav1d_get_bit(gb) as u8;
                                    if (*seg).globalmv != 0 {
                                        (*hdr).segmentation.seg_data.last_active_segid = i_7 as i8;
                                        (*hdr).segmentation.seg_data.preskip = 1 as u8;
                                    }
                                    i_7 += 1;
                                }
                                current_block = 12;
                            } else {
                                if !((*hdr).primary_ref_frame as i32 != 7) as i32
                                    as core::ffi::c_long
                                    != 0
                                {
                                    crate::platform::assertion(
                                        (::core::mem::transmute::<
                                            [u8; 16],
                                            [core::ffi::c_char; 16],
                                        >(*b"parse_frame_hdr\0"))
                                            .as_ptr(),
                                        b"obu.c\0" as *const u8 as *const core::ffi::c_char,
                                        787,
                                        b"hdr->primary_ref_frame != DAV1D_PRIMARY_REF_NONE\0"
                                            as *const u8 as *const core::ffi::c_char,
                                    );
                                } else {
                                };
                                let pri_ref: i32 =
                                    (*hdr).refidx[(*hdr).primary_ref_frame as usize] as i32;
                                if ((*c).refs[pri_ref as usize].p.p.frame_hdr).is_null() {
                                    current_block = 5;
                                } else {
                                    (*hdr).segmentation.seg_data =
                                        (*(*c).refs[pri_ref as usize].p.p.frame_hdr)
                                            .segmentation
                                            .seg_data;
                                    current_block = 12;
                                }
                            }
                        } else {
                            let mut i_8: i32 = 0;
                            while i_8 < DAV1D_MAX_SEGMENTS {
                                (*hdr).segmentation.seg_data.d[i_8 as usize].ref_0 = -1 as i8;
                                i_8 += 1;
                            }
                            current_block = 12;
                        }
                        match current_block {
                            5 => {}
                            _ => {
                                if (*hdr).quant.yac != 0 {
                                    (*hdr).delta.q.present = dav1d_get_bit(gb) as u8;
                                    if (*hdr).delta.q.present != 0 {
                                        (*hdr).delta.q.res_log2 = dav1d_get_bits(gb, 2) as u8;
                                        if (*hdr).allow_intrabc == 0 {
                                            (*hdr).delta.lf.present = dav1d_get_bit(gb) as u8;
                                            if (*hdr).delta.lf.present != 0 {
                                                (*hdr).delta.lf.res_log2 =
                                                    dav1d_get_bits(gb, 2) as u8;
                                                (*hdr).delta.lf.multi = dav1d_get_bit(gb) as u8;
                                            }
                                        }
                                    }
                                }
                                delta_lossless = ((*hdr).quant.ydc_delta == 0
                                    && (*hdr).quant.udc_delta == 0
                                    && (*hdr).quant.uac_delta == 0
                                    && (*hdr).quant.vdc_delta == 0
                                    && (*hdr).quant.vac_delta == 0)
                                    as i32;
                                (*hdr).all_lossless = 1 as u8;
                                let mut i_9: i32 = 0;
                                while i_9 < DAV1D_MAX_SEGMENTS {
                                    (*hdr).segmentation.qidx[i_9 as usize] =
                                        (if (*hdr).segmentation.enabled as i32 != 0 {
                                            iclip_u8(
                                                (*hdr).quant.yac as i32
                                                    + (*hdr).segmentation.seg_data.d[i_9 as usize]
                                                        .delta_q
                                                        as i32,
                                            )
                                        } else {
                                            (*hdr).quant.yac as i32
                                        }) as u8;
                                    (*hdr).segmentation.lossless[i_9 as usize] =
                                        ((*hdr).segmentation.qidx[i_9 as usize] == 0
                                            && delta_lossless != 0)
                                            as i32 as u8;
                                    (*hdr).all_lossless = ((*hdr).all_lossless as i32
                                        & (*hdr).segmentation.lossless[i_9 as usize] as i32)
                                        as u8;
                                    i_9 += 1;
                                }
                                if (*hdr).all_lossless as i32 != 0
                                    || (*hdr).allow_intrabc as i32 != 0
                                {
                                    (*hdr).loopfilter.mode_ref_delta_enabled = 1 as u8;
                                    (*hdr).loopfilter.mode_ref_delta_update = 1 as u8;
                                    (*hdr).loopfilter.mode_ref_deltas = default_mode_ref_deltas;
                                    current_block = 13;
                                } else {
                                    (*hdr).loopfilter.level_y[0] = dav1d_get_bits(gb, 6) as u8;
                                    (*hdr).loopfilter.level_y[1] = dav1d_get_bits(gb, 6) as u8;
                                    if (*seqhdr).monochrome == 0
                                        && ((*hdr).loopfilter.level_y[0] as i32 != 0
                                            || (*hdr).loopfilter.level_y[1] as i32 != 0)
                                    {
                                        (*hdr).loopfilter.level_u = dav1d_get_bits(gb, 6) as u8;
                                        (*hdr).loopfilter.level_v = dav1d_get_bits(gb, 6) as u8;
                                    }
                                    (*hdr).loopfilter.sharpness = dav1d_get_bits(gb, 3) as u8;
                                    if (*hdr).primary_ref_frame as i32 == DAV1D_PRIMARY_REF_NONE {
                                        (*hdr).loopfilter.mode_ref_deltas = default_mode_ref_deltas;
                                        current_block = 14;
                                    } else {
                                        let ref_0: i32 =
                                            (*hdr).refidx[(*hdr).primary_ref_frame as usize] as i32;
                                        if ((*c).refs[ref_0 as usize].p.p.frame_hdr).is_null() {
                                            current_block = 5;
                                        } else {
                                            (*hdr).loopfilter.mode_ref_deltas =
                                                (*(*c).refs[ref_0 as usize].p.p.frame_hdr)
                                                    .loopfilter
                                                    .mode_ref_deltas;
                                            current_block = 14;
                                        }
                                    }
                                    match current_block {
                                        5 => {}
                                        _ => {
                                            (*hdr).loopfilter.mode_ref_delta_enabled =
                                                dav1d_get_bit(gb) as u8;
                                            if (*hdr).loopfilter.mode_ref_delta_enabled != 0 {
                                                (*hdr).loopfilter.mode_ref_delta_update =
                                                    dav1d_get_bit(gb) as u8;
                                                if (*hdr).loopfilter.mode_ref_delta_update != 0 {
                                                    let mut i_10: i32 = 0;
                                                    while i_10 < 8 {
                                                        if dav1d_get_bit(gb) != 0 {
                                                            (*hdr)
                                                                .loopfilter
                                                                .mode_ref_deltas
                                                                .ref_delta
                                                                [i_10 as usize] =
                                                                dav1d_get_sbits(gb, 7) as i8;
                                                        }
                                                        i_10 += 1;
                                                    }
                                                    let mut i_11: i32 = 0;
                                                    while i_11 < 2 {
                                                        if dav1d_get_bit(gb) != 0 {
                                                            (*hdr)
                                                                .loopfilter
                                                                .mode_ref_deltas
                                                                .mode_delta
                                                                [i_11 as usize] =
                                                                dav1d_get_sbits(gb, 7) as i8;
                                                        }
                                                        i_11 += 1;
                                                    }
                                                }
                                            }
                                            current_block = 13;
                                        }
                                    }
                                }
                                match current_block {
                                    5 => {}
                                    _ => {
                                        if (*hdr).all_lossless == 0
                                            && (*seqhdr).cdef as i32 != 0
                                            && (*hdr).allow_intrabc == 0
                                        {
                                            (*hdr).cdef.damping = (dav1d_get_bits(gb, 2))
                                                .wrapping_add(3 as u32)
                                                as u8;
                                            (*hdr).cdef.n_bits = dav1d_get_bits(gb, 2) as u8;
                                            let mut i_12: i32 = 0;
                                            while i_12 < 1 << (*hdr).cdef.n_bits as i32 {
                                                (*hdr).cdef.y_strength[i_12 as usize] =
                                                    dav1d_get_bits(gb, 6) as u8;
                                                if (*seqhdr).monochrome == 0 {
                                                    (*hdr).cdef.uv_strength[i_12 as usize] =
                                                        dav1d_get_bits(gb, 6) as u8;
                                                }
                                                i_12 += 1;
                                            }
                                        }
                                        if ((*hdr).all_lossless == 0
                                            || (*hdr).super_res.enabled as i32 != 0)
                                            && (*seqhdr).restoration as i32 != 0
                                            && (*hdr).allow_intrabc == 0
                                        {
                                            (*hdr).restoration.type_0[0] =
                                                dav1d_get_bits(gb, 2) as Dav1dRestorationType;
                                            if (*seqhdr).monochrome == 0 {
                                                (*hdr).restoration.type_0[1] =
                                                    dav1d_get_bits(gb, 2) as Dav1dRestorationType;
                                                (*hdr).restoration.type_0[2] =
                                                    dav1d_get_bits(gb, 2) as Dav1dRestorationType;
                                            }
                                            if (*hdr).restoration.type_0[0] as u32 != 0
                                                || (*hdr).restoration.type_0[1] as u32 != 0
                                                || (*hdr).restoration.type_0[2] as u32 != 0
                                            {
                                                (*hdr).restoration.unit_size[0] =
                                                    (6 + (*seqhdr).sb128 as i32) as u8;
                                                if dav1d_get_bit(gb) != 0 {
                                                    (*hdr).restoration.unit_size[0] =
                                                        ((*hdr).restoration.unit_size[0])
                                                            .wrapping_add(1);
                                                    if (*seqhdr).sb128 == 0 {
                                                        (*hdr).restoration.unit_size[0] = ((*hdr)
                                                            .restoration
                                                            .unit_size[0]
                                                            as u32)
                                                            .wrapping_add(dav1d_get_bit(gb))
                                                            as u8
                                                            as u8;
                                                    }
                                                }
                                                (*hdr).restoration.unit_size[1] =
                                                    (*hdr).restoration.unit_size[0];
                                                if ((*hdr).restoration.type_0[1] as u32 != 0
                                                    || (*hdr).restoration.type_0[2] as u32 != 0)
                                                    && (*seqhdr).ss_hor as i32 == 1
                                                    && (*seqhdr).ss_ver as i32 == 1
                                                {
                                                    (*hdr).restoration.unit_size[1] =
                                                        ((*hdr).restoration.unit_size[1] as u32)
                                                            .wrapping_sub(dav1d_get_bit(gb))
                                                            as u8
                                                            as u8;
                                                }
                                            } else {
                                                (*hdr).restoration.unit_size[0] = 8 as u8;
                                            }
                                        }
                                        if (*hdr).all_lossless == 0 {
                                            (*hdr).txfm_mode = (if dav1d_get_bit(gb) != 0 {
                                                DAV1D_TX_SWITCHABLE as i32
                                            } else {
                                                DAV1D_TX_LARGEST as i32
                                            })
                                                as Dav1dTxfmMode;
                                        }
                                        if (*hdr).frame_type as u32 & 1 as u32 != 0 {
                                            (*hdr).switchable_comp_refs = dav1d_get_bit(gb) as u8;
                                        }
                                        if (*hdr).switchable_comp_refs as i32 != 0
                                            && (*hdr).frame_type as u32 & 1 as u32 != 0
                                            && (*seqhdr).order_hint as i32 != 0
                                        {
                                            let poc: i32 = (*hdr).frame_offset as i32;
                                            let mut off_before: i32 = -1;
                                            let mut off_after: i32 = -1;
                                            let mut off_before_idx: i32 = 0;
                                            let mut off_after_idx: i32 = 0;
                                            let mut i_13: i32 = 0;
                                            loop {
                                                if !(i_13 < 7) {
                                                    current_block = 15;
                                                    break;
                                                }
                                                if ((*c).refs
                                                    [(*hdr).refidx[i_13 as usize] as usize]
                                                    .p
                                                    .p
                                                    .frame_hdr)
                                                    .is_null()
                                                {
                                                    current_block = 5;
                                                    break;
                                                }
                                                let refpoc: i32 = (*(*c).refs
                                                    [(*hdr).refidx[i_13 as usize] as usize]
                                                    .p
                                                    .p
                                                    .frame_hdr)
                                                    .frame_offset
                                                    as i32;
                                                let diff_0: i32 = get_poc_diff(
                                                    (*seqhdr).order_hint_n_bits as i32,
                                                    refpoc,
                                                    poc,
                                                )
                                                    as i32;
                                                if diff_0 > 0 {
                                                    if off_after < 0
                                                        || get_poc_diff(
                                                            (*seqhdr).order_hint_n_bits as i32,
                                                            off_after,
                                                            refpoc,
                                                        ) > 0
                                                    {
                                                        off_after = refpoc;
                                                        off_after_idx = i_13;
                                                    }
                                                } else if diff_0 < 0
                                                    && (off_before < 0
                                                        || get_poc_diff(
                                                            (*seqhdr).order_hint_n_bits as i32,
                                                            refpoc,
                                                            off_before,
                                                        ) > 0)
                                                {
                                                    off_before = refpoc;
                                                    off_before_idx = i_13;
                                                }
                                                i_13 += 1;
                                            }
                                            match current_block {
                                                5 => {}
                                                _ => {
                                                    if off_before | off_after >= 0 {
                                                        (*hdr).skip_mode_refs[0] =
                                                            imin(off_before_idx, off_after_idx)
                                                                as i8;
                                                        (*hdr).skip_mode_refs[1] =
                                                            imax(off_before_idx, off_after_idx)
                                                                as i8;
                                                        (*hdr).skip_mode_allowed = 1 as u8;
                                                        current_block = 16;
                                                    } else if off_before >= 0 {
                                                        let mut off_before2: i32 = -1;
                                                        let mut off_before2_idx: i32 = 0;
                                                        let mut i_14: i32 = 0;
                                                        loop {
                                                            if !(i_14 < 7) {
                                                                current_block = 17;
                                                                break;
                                                            }
                                                            if ((*c).refs[(*hdr).refidx
                                                                [i_14 as usize]
                                                                as usize]
                                                                .p
                                                                .p
                                                                .frame_hdr)
                                                                .is_null()
                                                            {
                                                                current_block = 5;
                                                                break;
                                                            }
                                                            let refpoc_0: i32 = (*(*c).refs[(*hdr)
                                                                .refidx
                                                                [i_14 as usize]
                                                                as usize]
                                                                .p
                                                                .p
                                                                .frame_hdr)
                                                                .frame_offset
                                                                as i32;
                                                            if get_poc_diff(
                                                                (*seqhdr).order_hint_n_bits as i32,
                                                                refpoc_0,
                                                                off_before,
                                                            ) < 0
                                                            {
                                                                if off_before2 < 0
                                                                    || get_poc_diff(
                                                                        (*seqhdr).order_hint_n_bits
                                                                            as i32,
                                                                        refpoc_0,
                                                                        off_before2,
                                                                    ) > 0
                                                                {
                                                                    off_before2 = refpoc_0;
                                                                    off_before2_idx = i_14;
                                                                }
                                                            }
                                                            i_14 += 1;
                                                        }
                                                        match current_block {
                                                            5 => {}
                                                            _ => {
                                                                if off_before2 >= 0 {
                                                                    (*hdr).skip_mode_refs[0] = imin(
                                                                        off_before_idx,
                                                                        off_before2_idx,
                                                                    )
                                                                        as i8;
                                                                    (*hdr).skip_mode_refs[1] = imax(
                                                                        off_before_idx,
                                                                        off_before2_idx,
                                                                    )
                                                                        as i8;
                                                                    (*hdr).skip_mode_allowed =
                                                                        1 as u8;
                                                                }
                                                                current_block = 16;
                                                            }
                                                        }
                                                    } else {
                                                        current_block = 16;
                                                    }
                                                }
                                            }
                                        } else {
                                            current_block = 16;
                                        }
                                        match current_block {
                                            5 => {}
                                            _ => {
                                                if (*hdr).skip_mode_allowed != 0 {
                                                    (*hdr).skip_mode_enabled =
                                                        dav1d_get_bit(gb) as u8;
                                                }
                                                if (*hdr).error_resilient_mode == 0
                                                    && (*hdr).frame_type as u32 & 1 as u32 != 0
                                                    && (*seqhdr).warped_motion as i32 != 0
                                                {
                                                    (*hdr).warp_motion = dav1d_get_bit(gb) as u8;
                                                }
                                                (*hdr).reduced_txtp_set = dav1d_get_bit(gb) as u8;
                                                let mut i_15: i32 = 0;
                                                while i_15 < 7 {
                                                    (*hdr).gmv[i_15 as usize] =
                                                        dav1d_default_wm_params;
                                                    i_15 += 1;
                                                }
                                                if (*hdr).frame_type as u32 & 1 as u32 != 0 {
                                                    let mut i_16: i32 = 0;
                                                    loop {
                                                        if !(i_16 < 7) {
                                                            current_block = 18;
                                                            break;
                                                        }
                                                        (*hdr).gmv[i_16 as usize].type_0 =
                                                            (if dav1d_get_bit(gb) == 0 {
                                                                DAV1D_WM_TYPE_IDENTITY as i32
                                                            } else if dav1d_get_bit(gb) != 0 {
                                                                DAV1D_WM_TYPE_ROT_ZOOM as i32
                                                            } else if dav1d_get_bit(gb) != 0 {
                                                                DAV1D_WM_TYPE_TRANSLATION as i32
                                                            } else {
                                                                DAV1D_WM_TYPE_AFFINE as i32
                                                            })
                                                                as Dav1dWarpedMotionType;
                                                        if !((*hdr).gmv[i_16 as usize].type_0
                                                            as u32
                                                            == DAV1D_WM_TYPE_IDENTITY as i32 as u32)
                                                        {
                                                            let mut ref_gmv: *const Dav1dWarpedMotionParams = 0
                                                                as *const Dav1dWarpedMotionParams;
                                                            if (*hdr).primary_ref_frame as i32
                                                                == DAV1D_PRIMARY_REF_NONE
                                                            {
                                                                ref_gmv = &dav1d_default_wm_params;
                                                            } else {
                                                                let pri_ref_0: i32 = (*hdr).refidx
                                                                    [(*hdr).primary_ref_frame
                                                                        as usize]
                                                                    as i32;
                                                                if ((*c).refs[pri_ref_0 as usize]
                                                                    .p
                                                                    .p
                                                                    .frame_hdr)
                                                                    .is_null()
                                                                {
                                                                    current_block = 5;
                                                                    break;
                                                                }
                                                                ref_gmv = &raw mut *((*(*((*c)
                                                                    .refs)
                                                                    .as_mut_ptr()
                                                                    .offset(pri_ref_0 as isize))
                                                                .p
                                                                .p
                                                                .frame_hdr)
                                                                    .gmv)
                                                                    .as_mut_ptr()
                                                                    .offset(i_16 as isize)
                                                                    as *mut Dav1dWarpedMotionParams;
                                                            }
                                                            let mat: *mut i32 =
                                                                ((*hdr).gmv[i_16 as usize].matrix)
                                                                    .as_mut_ptr();
                                                            let ref_mat: *const i32 =
                                                                ((*ref_gmv).matrix).as_ptr();
                                                            let mut bits: i32 = 0;
                                                            let mut shift: i32 = 0;
                                                            if (*hdr).gmv[i_16 as usize].type_0
                                                                as u32
                                                                >= DAV1D_WM_TYPE_ROT_ZOOM as i32
                                                                    as u32
                                                            {
                                                                *mat.offset(2) = ((1 << 16)
                                                                    + 2 * dav1d_get_bits_subexp(
                                                                        gb,
                                                                        *ref_mat.offset(2)
                                                                            - (1 << 16)
                                                                            >> 1,
                                                                        12 as u32,
                                                                    ))
                                                                    as i32;
                                                                *mat.offset(3) = (2
                                                                    * dav1d_get_bits_subexp(
                                                                        gb,
                                                                        *ref_mat.offset(3) >> 1,
                                                                        12 as u32,
                                                                    ))
                                                                    as i32;
                                                                bits = 12;
                                                                shift = 10;
                                                            } else {
                                                                bits = 9 - ((*hdr).hp == 0) as i32;
                                                                shift =
                                                                    13 + ((*hdr).hp == 0) as i32;
                                                            }
                                                            if (*hdr).gmv[i_16 as usize].type_0
                                                                as u32
                                                                == DAV1D_WM_TYPE_AFFINE as i32
                                                                    as u32
                                                            {
                                                                *mat.offset(4) = (2
                                                                    * dav1d_get_bits_subexp(
                                                                        gb,
                                                                        *ref_mat.offset(4) >> 1,
                                                                        12 as u32,
                                                                    ))
                                                                    as i32;
                                                                *mat.offset(5) = ((1 << 16)
                                                                    + 2 * dav1d_get_bits_subexp(
                                                                        gb,
                                                                        *ref_mat.offset(5)
                                                                            - (1 << 16)
                                                                            >> 1,
                                                                        12 as u32,
                                                                    ))
                                                                    as i32;
                                                            } else {
                                                                *mat.offset(4) = -*mat.offset(3);
                                                                *mat.offset(5) = *mat.offset(2);
                                                            }
                                                            *mat.offset(0) = (dav1d_get_bits_subexp(
                                                                gb,
                                                                *ref_mat.offset(0) >> shift,
                                                                bits as u32,
                                                            ) * (1 << shift))
                                                                as i32;
                                                            *mat.offset(1) = (dav1d_get_bits_subexp(
                                                                gb,
                                                                *ref_mat.offset(1) >> shift,
                                                                bits as u32,
                                                            ) * (1 << shift))
                                                                as i32;
                                                        }
                                                        i_16 += 1;
                                                    }
                                                } else {
                                                    current_block = 18;
                                                }
                                                match current_block {
                                                    5 => {}
                                                    _ => {
                                                        if (*seqhdr).film_grain_present as i32 != 0
                                                            && ((*hdr).show_frame as i32 != 0
                                                                || (*hdr).showable_frame as i32
                                                                    != 0)
                                                        {
                                                            (*hdr).film_grain.present =
                                                                dav1d_get_bit(gb) as u8;
                                                            if (*hdr).film_grain.present != 0 {
                                                                let seed: u32 =
                                                                    dav1d_get_bits(gb, 16) as u32;
                                                                (*hdr).film_grain.update = ((*hdr)
                                                                    .frame_type
                                                                    as u32
                                                                    != DAV1D_FRAME_TYPE_INTER as i32
                                                                        as u32
                                                                    || dav1d_get_bit(gb) != 0)
                                                                    as i32
                                                                    as u8;
                                                                if (*hdr).film_grain.update == 0 {
                                                                    let refidx_0: i32 =
                                                                        dav1d_get_bits(gb, 3)
                                                                            as i32;
                                                                    let mut i_17: i32 = 0;
                                                                    i_17 = 0;
                                                                    while i_17 < 7 {
                                                                        if (*hdr).refidx
                                                                            [i_17 as usize]
                                                                            as i32
                                                                            == refidx_0
                                                                        {
                                                                            break;
                                                                        }
                                                                        i_17 += 1;
                                                                    }
                                                                    if i_17 == 7
                                                                        || ((*c).refs
                                                                            [refidx_0 as usize]
                                                                            .p
                                                                            .p
                                                                            .frame_hdr)
                                                                            .is_null()
                                                                    {
                                                                        current_block = 5;
                                                                    } else {
                                                                        (*hdr).film_grain.data =
                                                                            (*(*c).refs[refidx_0
                                                                                as usize]
                                                                                .p
                                                                                .p
                                                                                .frame_hdr)
                                                                                .film_grain
                                                                                .data;
                                                                        (*hdr)
                                                                            .film_grain
                                                                            .data
                                                                            .seed = seed;
                                                                        current_block = 19;
                                                                    }
                                                                } else {
                                                                    let fgd: *mut Dav1dFilmGrainData = &raw mut (*hdr)
                                                                        .film_grain
                                                                        .data;
                                                                    (*fgd).seed = seed;
                                                                    (*fgd).num_y_points =
                                                                        dav1d_get_bits(gb, 4)
                                                                            as i32;
                                                                    if (*fgd).num_y_points > 14 {
                                                                        current_block = 5;
                                                                    } else {
                                                                        let mut i_18: i32 = 0;
                                                                        loop {
                                                                            if !(i_18
                                                                                < (*fgd)
                                                                                    .num_y_points)
                                                                            {
                                                                                current_block = 20;
                                                                                break;
                                                                            }
                                                                            (*fgd).y_points
                                                                                [i_18 as usize]
                                                                                [0] = dav1d_get_bits(
                                                                                gb, 8,
                                                                            )
                                                                                as u8;
                                                                            if i_18 != 0
                                                                                && (*fgd)
                                                                                    .y_points[(i_18 - 1)
                                                                                    as usize][0]
                                                                                    as i32
                                                                                    >= (*fgd)
                                                                                        .y_points[i_18 as usize][0]
                                                                                        as i32
                                                                            {
                                                                                current_block = 5;
                                                                                break;
                                                                            }
                                                                            (*fgd).y_points
                                                                                [i_18 as usize]
                                                                                [1] = dav1d_get_bits(
                                                                                gb, 8,
                                                                            )
                                                                                as u8;
                                                                            i_18 += 1;
                                                                        }
                                                                        match current_block {
                                                                            5 => {}
                                                                            _ => {
                                                                                if (*seqhdr)
                                                                                    .monochrome
                                                                                    == 0
                                                                                {
                                                                                    (*fgd).chroma_scaling_from_luma = dav1d_get_bit(gb)
                                                                                        as i32;
                                                                                }
                                                                                if (*seqhdr).monochrome as i32 != 0
                                                                                    || (*fgd).chroma_scaling_from_luma != 0
                                                                                    || (*seqhdr).ss_ver as i32
                                                                                        == 1
                                                                                        && (*seqhdr).ss_hor as i32
                                                                                            == 1 && (*fgd).num_y_points == 0
                                                                                {
                                                                                    (*fgd).num_uv_points[1] = 0;
                                                                                    (*fgd).num_uv_points[0] = (*fgd)
                                                                                        .num_uv_points[1];
                                                                                    current_block = 21;
                                                                                } else {
                                                                                    let mut pl: i32 = 0;
                                                                                    's_1915: loop {
                                                                                        if !(pl < 2) {
                                                                                            current_block = 21;
                                                                                            break;
                                                                                        }
                                                                                        (*fgd).num_uv_points[pl as usize] = dav1d_get_bits(
                                                                                            gb,
                                                                                            4,
                                                                                        ) as i32;
                                                                                        if (*fgd).num_uv_points[pl as usize]
                                                                                            > 10
                                                                                        {
                                                                                            current_block = 5;
                                                                                            break;
                                                                                        }
                                                                                        let mut i_19: i32 = 0;
                                                                                        while i_19 < (*fgd).num_uv_points[pl as usize] {
                                                                                            (*fgd)
                                                                                                .uv_points[pl
                                                                                                as usize][i_19 as usize][0] = dav1d_get_bits(
                                                                                                gb,
                                                                                                8,
                                                                                            ) as u8;
                                                                                            if i_19 != 0
                                                                                                && (*fgd)
                                                                                                    .uv_points[pl
                                                                                                    as usize][(i_19 - 1)
                                                                                                    as usize][0]
                                                                                                    as i32
                                                                                                    >= (*fgd)
                                                                                                        .uv_points[pl
                                                                                                        as usize][i_19 as usize][0]
                                                                                                        as i32
                                                                                            {
                                                                                                current_block = 5;
                                                                                                break 's_1915;
                                                                                            }
                                                                                            (*fgd)
                                                                                                .uv_points[pl
                                                                                                as usize][i_19 as usize][1] = dav1d_get_bits(
                                                                                                gb,
                                                                                                8,
                                                                                            ) as u8;
                                                                                            i_19 += 1;
                                                                                        }
                                                                                        pl += 1;
                                                                                    }
                                                                                }
                                                                                match current_block {
                                                                                    5 => {}
                                                                                    _ => {
                                                                                        if (*seqhdr).ss_hor as i32
                                                                                            == 1
                                                                                            && (*seqhdr).ss_ver as i32
                                                                                                == 1
                                                                                            && ((*fgd).num_uv_points[0]
                                                                                                != 0) as i32
                                                                                                != ((*fgd).num_uv_points[1]
                                                                                                    != 0) as i32
                                                                                        {
                                                                                            current_block = 5;
                                                                                        } else {
                                                                                            (*fgd).scaling_shift = (dav1d_get_bits(
                                                                                                gb,
                                                                                                2,
                                                                                            ))
                                                                                                .wrapping_add(8 as u32) as i32;
                                                                                            (*fgd).ar_coeff_lag = dav1d_get_bits(
                                                                                                gb,
                                                                                                2,
                                                                                            ) as i32;
                                                                                            let num_y_pos: i32 = 2
                                                                                                * (*fgd).ar_coeff_lag
                                                                                                * ((*fgd).ar_coeff_lag + 1);
                                                                                            if (*fgd).num_y_points != 0 {
                                                                                                let mut i_20: i32 = 0;
                                                                                                while i_20 < num_y_pos {
                                                                                                    (*fgd).ar_coeffs_y[i_20 as usize] = (dav1d_get_bits(
                                                                                                        gb,
                                                                                                        8,
                                                                                                    ))
                                                                                                        .wrapping_sub(128 as u32) as i8;
                                                                                                    i_20 += 1;
                                                                                                }
                                                                                            }
                                                                                            let mut pl_0: i32 = 0;
                                                                                            while pl_0 < 2 {
                                                                                                if (*fgd).num_uv_points[pl_0 as usize] != 0
                                                                                                    || (*fgd).chroma_scaling_from_luma != 0
                                                                                                {
                                                                                                    let num_uv_pos: i32 = num_y_pos
                                                                                                        + ((*fgd).num_y_points != 0) as i32;
                                                                                                    let mut i_21: i32 = 0;
                                                                                                    while i_21 < num_uv_pos {
                                                                                                        (*fgd).ar_coeffs_uv[pl_0 as usize][i_21 as usize] = (dav1d_get_bits(
                                                                                                            gb,
                                                                                                            8,
                                                                                                        ))
                                                                                                            .wrapping_sub(128 as u32) as i8;
                                                                                                        i_21 += 1;
                                                                                                    }
                                                                                                    if (*fgd).num_y_points == 0 {
                                                                                                        (*fgd).ar_coeffs_uv[pl_0 as usize][num_uv_pos as usize] = 0
                                                                                                            as i8;
                                                                                                    }
                                                                                                }
                                                                                                pl_0 += 1;
                                                                                            }
                                                                                            (*fgd).ar_coeff_shift = (dav1d_get_bits(
                                                                                                gb,
                                                                                                2,
                                                                                            ))
                                                                                                .wrapping_add(6 as u32) as u64;
                                                                                            (*fgd).grain_scale_shift = dav1d_get_bits(
                                                                                                gb,
                                                                                                2,
                                                                                            ) as i32;
                                                                                            let mut pl_1: i32 = 0;
                                                                                            while pl_1 < 2 {
                                                                                                if (*fgd).num_uv_points[pl_1 as usize] != 0 {
                                                                                                    (*fgd).uv_mult[pl_1 as usize] = (dav1d_get_bits(
                                                                                                        gb,
                                                                                                        8,
                                                                                                    ))
                                                                                                        .wrapping_sub(128 as u32) as i32;
                                                                                                    (*fgd).uv_luma_mult[pl_1 as usize] = (dav1d_get_bits(
                                                                                                        gb,
                                                                                                        8,
                                                                                                    ))
                                                                                                        .wrapping_sub(128 as u32) as i32;
                                                                                                    (*fgd).uv_offset[pl_1 as usize] = (dav1d_get_bits(
                                                                                                        gb,
                                                                                                        9,
                                                                                                    ))
                                                                                                        .wrapping_sub(256 as u32) as i32;
                                                                                                }
                                                                                                pl_1 += 1;
                                                                                            }
                                                                                            (*fgd).overlap_flag = dav1d_get_bit(gb) as i32;
                                                                                            (*fgd).clip_to_restricted_range = dav1d_get_bit(gb)
                                                                                                as i32;
                                                                                            current_block = 19;
                                                                                        }
                                                                                    }
                                                                                }
                                                                            }
                                                                        }
                                                                    }
                                                                }
                                                            } else {
                                                                current_block = 19;
                                                            }
                                                        } else {
                                                            current_block = 19;
                                                        }
                                                        match current_block {
                                                            5 => {}
                                                            _ => return 0,
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    dav1d_log(
        c,
        b"Error parsing frame header\n\0" as *const u8 as *const core::ffi::c_char,
    );
    return -22;
}
unsafe extern "C" fn parse_tile_hdr(c: *mut Dav1dContext, gb: *mut GetBits) {
    let n_tiles: i32 = (*(*c).frame_hdr).tiling.cols as i32 * (*(*c).frame_hdr).tiling.rows as i32;
    let have_tile_pos: i32 = (if n_tiles > 1 {
        dav1d_get_bit(gb)
    } else {
        0 as u32
    }) as i32;
    if have_tile_pos != 0 {
        let n_bits: i32 =
            (*(*c).frame_hdr).tiling.log2_cols as i32 + (*(*c).frame_hdr).tiling.log2_rows as i32;
        (*((*c).tile).offset((*c).n_tile_data as isize)).start = dav1d_get_bits(gb, n_bits) as i32;
        (*((*c).tile).offset((*c).n_tile_data as isize)).end = dav1d_get_bits(gb, n_bits) as i32;
    } else {
        (*((*c).tile).offset((*c).n_tile_data as isize)).start = 0;
        (*((*c).tile).offset((*c).n_tile_data as isize)).end = n_tiles - 1;
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_parse_obus")]
pub unsafe extern "C" fn dav1d_parse_obus(c: *mut Dav1dContext, in_0: *mut Dav1dData) -> isize {
    let mut type_0: Dav1dObuType = 0 as Dav1dObuType;
    let mut has_extension: i32 = 0;
    let mut has_length_field: i32 = 0;
    let mut temporal_id: i32 = 0;
    let mut spatial_id: i32 = 0;
    let mut current_block: u64;
    let mut gb: GetBits = GetBits {
        state: 0,
        bits_left: 0,
        error: 0,
        ptr: 0 as *const u8,
        ptr_start: 0 as *const u8,
        ptr_end: 0 as *const u8,
    };
    let mut res: i32 = 0;
    dav1d_init_get_bits(&raw mut gb, (*in_0).data, (*in_0).sz);
    let obu_forbidden_bit: i32 = dav1d_get_bit(&raw mut gb) as i32;
    if !((*c).strict_std_compliance != 0 && obu_forbidden_bit != 0) {
        type_0 = dav1d_get_bits(&raw mut gb, 4) as Dav1dObuType;
        has_extension = dav1d_get_bit(&raw mut gb) as i32;
        has_length_field = dav1d_get_bit(&raw mut gb) as i32;
        dav1d_get_bit(&raw mut gb);
        temporal_id = 0;
        spatial_id = 0;
        if has_extension != 0 {
            temporal_id = dav1d_get_bits(&raw mut gb, 3) as i32;
            spatial_id = dav1d_get_bits(&raw mut gb, 2) as i32;
            dav1d_get_bits(&raw mut gb, 3);
        }
        if has_length_field != 0 {
            let len: usize = dav1d_get_uleb128(&raw mut gb) as usize;
            if len > (gb.ptr_end).offset_from(gb.ptr) as isize as usize {
                current_block = 22;
            } else {
                gb.ptr_end = (gb.ptr).offset(len as isize);
                current_block = 23;
            }
        } else {
            current_block = 23;
        }
        match current_block {
            22 => {}
            _ => {
                if !(gb.error != 0) {
                    if !(gb.bits_left == 0) as i32 as core::ffi::c_long != 0 {
                        crate::platform::assertion(
                            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                                *b"dav1d_parse_obus\0",
                            ))
                            .as_ptr(),
                            b"obu.c\0" as *const u8 as *const core::ffi::c_char,
                            1200,
                            b"gb.bits_left == 0\0" as *const u8 as *const core::ffi::c_char,
                        );
                    } else {
                    };
                    if type_0 as u32 != DAV1D_OBU_SEQ_HDR as i32 as u32
                        && type_0 as u32 != DAV1D_OBU_TD as i32 as u32
                        && has_extension != 0
                        && (*c).operating_point_idc != 0 as u32
                    {
                        let in_temporal_layer: i32 =
                            ((*c).operating_point_idc >> temporal_id & 1 as u32) as i32;
                        let in_spatial_layer: i32 =
                            ((*c).operating_point_idc >> spatial_id + 8 & 1 as u32) as i32;
                        if in_temporal_layer == 0 || in_spatial_layer == 0 {
                            return (gb.ptr_end).offset_from(gb.ptr_start) as isize;
                        }
                    }
                    match type_0 as u32 {
                        1 => {
                            let mut ref_0: *mut Dav1dRef = dav1d_ref_create_using_pool(
                                (*c).seq_hdr_pool,
                                ::core::mem::size_of::<Dav1dSequenceHeader>() as usize,
                            );
                            if ref_0.is_null() {
                                return -12 as isize;
                            }
                            let seq_hdr: *mut Dav1dSequenceHeader =
                                (*ref_0).data as *mut Dav1dSequenceHeader;
                            res = parse_seq_hdr(seq_hdr, &raw mut gb, (*c).strict_std_compliance);
                            if res < 0 {
                                dav1d_log(
                                    c,
                                    b"Error parsing sequence header\n\0" as *const u8
                                        as *const core::ffi::c_char,
                                );
                                dav1d_ref_dec(&raw mut ref_0);
                                current_block = 22;
                            } else {
                                let op_idx: i32 = if (*c).operating_point
                                    < (*seq_hdr).num_operating_points as i32
                                {
                                    (*c).operating_point
                                } else {
                                    0
                                };
                                (*c).operating_point_idc =
                                    (*seq_hdr).operating_points[op_idx as usize].idc as u32;
                                let spatial_mask: u32 = (*c).operating_point_idc >> 8;
                                (*c).max_spatial_id = if spatial_mask != 0 {
                                    ulog2(spatial_mask)
                                } else {
                                    0
                                };
                                if ((*c).seq_hdr).is_null() {
                                    (*c).frame_hdr = 0 as *mut Dav1dFrameHeader;
                                    (*c).frame_flags = ::core::mem::transmute::<u32, PictureFlags>(
                                        (*c).frame_flags as u32
                                            | PICTURE_FLAG_NEW_SEQUENCE as i32 as u32,
                                    );
                                } else if memcmp(
                                    seq_hdr as *const core::ffi::c_void,
                                    (*c).seq_hdr as *const core::ffi::c_void,
                                    424 as usize,
                                ) != 0
                                {
                                    (*c).frame_hdr = 0 as *mut Dav1dFrameHeader;
                                    (*c).mastering_display = 0 as *mut Dav1dMasteringDisplay;
                                    (*c).content_light = 0 as *mut Dav1dContentLightLevel;
                                    dav1d_ref_dec(&raw mut (*c).mastering_display_ref);
                                    dav1d_ref_dec(&raw mut (*c).content_light_ref);
                                    let mut i: i32 = 0;
                                    while i < 8 {
                                        if !((*c).refs[i as usize].p.p.frame_hdr).is_null() {
                                            dav1d_thread_picture_unref(
                                                &raw mut (*((*c).refs)
                                                    .as_mut_ptr()
                                                    .offset(i as isize))
                                                .p,
                                            );
                                        }
                                        dav1d_ref_dec(
                                            &raw mut (*((*c).refs).as_mut_ptr().offset(i as isize))
                                                .segmap,
                                        );
                                        dav1d_ref_dec(
                                            &raw mut (*((*c).refs).as_mut_ptr().offset(i as isize))
                                                .refmvs,
                                        );
                                        dav1d_cdf_thread_unref(
                                            &raw mut *((*c).cdf).as_mut_ptr().offset(i as isize),
                                        );
                                        i += 1;
                                    }
                                    (*c).frame_flags = ::core::mem::transmute::<u32, PictureFlags>(
                                        (*c).frame_flags as u32
                                            | PICTURE_FLAG_NEW_SEQUENCE as i32 as u32,
                                    );
                                } else if memcmp(
                                    ((*seq_hdr).operating_parameter_info).as_mut_ptr()
                                        as *const core::ffi::c_void,
                                    ((*(*c).seq_hdr).operating_parameter_info).as_mut_ptr()
                                        as *const core::ffi::c_void,
                                    ::core::mem::size_of::<
                                        [Dav1dSequenceHeaderOperatingParameterInfo; 32],
                                    >() as usize,
                                ) != 0
                                {
                                    (*c).frame_flags = ::core::mem::transmute::<u32, PictureFlags>(
                                        (*c).frame_flags as u32
                                            | PICTURE_FLAG_NEW_OP_PARAMS_INFO as i32 as u32,
                                    );
                                }
                                dav1d_ref_dec(&raw mut (*c).seq_hdr_ref);
                                (*c).seq_hdr_ref = ref_0;
                                (*c).seq_hdr = seq_hdr;
                                current_block = 24;
                            }
                        }
                        7 => {
                            if !((*c).frame_hdr).is_null() {
                                current_block = 24;
                            } else {
                                current_block = 25;
                            }
                        }
                        6 | 3 => {
                            current_block = 25;
                        }
                        4 => {
                            current_block = 26;
                        }
                        5 => {
                            let meta_type: ObuMetaType =
                                dav1d_get_uleb128(&raw mut gb) as ObuMetaType;
                            if gb.error != 0 {
                                current_block = 22;
                            } else {
                                match meta_type as u32 {
                                    1 => {
                                        let mut ref_1: *mut Dav1dRef =
                                            dav1d_ref_create(::core::mem::size_of::<
                                                Dav1dContentLightLevel,
                                            >(
                                            )
                                                as usize);
                                        if ref_1.is_null() {
                                            return -12 as isize;
                                        }
                                        let content_light: *mut Dav1dContentLightLevel =
                                            (*ref_1).data as *mut Dav1dContentLightLevel;
                                        (*content_light).max_content_light_level =
                                            dav1d_get_bits(&raw mut gb, 16) as u16;
                                        (*content_light).max_frame_average_light_level =
                                            dav1d_get_bits(&raw mut gb, 16) as u16;
                                        if check_trailing_bits(
                                            &raw mut gb,
                                            (*c).strict_std_compliance,
                                        ) < 0
                                        {
                                            dav1d_ref_dec(&raw mut ref_1);
                                            current_block = 22;
                                        } else {
                                            dav1d_ref_dec(&raw mut (*c).content_light_ref);
                                            (*c).content_light = content_light;
                                            (*c).content_light_ref = ref_1;
                                            current_block = 24;
                                        }
                                    }
                                    2 => {
                                        let mut ref_2: *mut Dav1dRef =
                                            dav1d_ref_create(::core::mem::size_of::<
                                                Dav1dMasteringDisplay,
                                            >(
                                            )
                                                as usize);
                                        if ref_2.is_null() {
                                            return -12 as isize;
                                        }
                                        let mastering_display: *mut Dav1dMasteringDisplay =
                                            (*ref_2).data as *mut Dav1dMasteringDisplay;
                                        let mut i_1: i32 = 0;
                                        while i_1 < 3 {
                                            (*mastering_display).primaries[i_1 as usize][0] =
                                                dav1d_get_bits(&raw mut gb, 16) as u16;
                                            (*mastering_display).primaries[i_1 as usize][1] =
                                                dav1d_get_bits(&raw mut gb, 16) as u16;
                                            i_1 += 1;
                                        }
                                        (*mastering_display).white_point[0] =
                                            dav1d_get_bits(&raw mut gb, 16) as u16;
                                        (*mastering_display).white_point[1] =
                                            dav1d_get_bits(&raw mut gb, 16) as u16;
                                        (*mastering_display).max_luminance =
                                            dav1d_get_bits(&raw mut gb, 32) as u32;
                                        (*mastering_display).min_luminance =
                                            dav1d_get_bits(&raw mut gb, 32) as u32;
                                        if check_trailing_bits(
                                            &raw mut gb,
                                            (*c).strict_std_compliance,
                                        ) < 0
                                        {
                                            dav1d_ref_dec(&raw mut ref_2);
                                            current_block = 22;
                                        } else {
                                            dav1d_ref_dec(&raw mut (*c).mastering_display_ref);
                                            (*c).mastering_display = mastering_display;
                                            (*c).mastering_display_ref = ref_2;
                                            current_block = 24;
                                        }
                                    }
                                    4 => {
                                        let mut payload_size: isize =
                                            (gb.ptr_end).offset_from(gb.ptr) as isize;
                                        while payload_size > 0 as isize
                                            && *(gb.ptr)
                                                .offset((payload_size - 1 as isize) as isize)
                                                == 0
                                        {
                                            payload_size -= 1;
                                        }
                                        payload_size -= 1;
                                        let mut country_code_extension_byte: i32 = 0;
                                        let country_code: i32 =
                                            dav1d_get_bits(&raw mut gb, 8) as i32;
                                        payload_size -= 1;
                                        if country_code == 0xff {
                                            country_code_extension_byte =
                                                dav1d_get_bits(&raw mut gb, 8) as i32;
                                            payload_size -= 1;
                                        }
                                        if payload_size <= 0 as isize
                                            || *(gb.ptr).offset(payload_size as isize) as i32
                                                != 0x80
                                        {
                                            dav1d_log(
                                                c,
                                                b"Malformed ITU-T T.35 metadata message format\n\0"
                                                    as *const u8
                                                    as *const core::ffi::c_char,
                                            );
                                            current_block = 24;
                                        } else if (*c).n_itut_t35 + 1
                                            > i32::MAX
                                                / ::core::mem::size_of::<Dav1dITUTT35>() as i32
                                        {
                                            current_block = 22;
                                        } else {
                                            let itut_t35: *mut Dav1dITUTT35 = realloc(
                                                (*c).itut_t35 as *mut core::ffi::c_void,
                                                (((*c).n_itut_t35 + 1) as usize).wrapping_mul(
                                                    ::core::mem::size_of::<Dav1dITUTT35>() as usize,
                                                ),
                                            )
                                                as *mut Dav1dITUTT35;
                                            if itut_t35.is_null() {
                                                current_block = 22;
                                            } else {
                                                (*c).itut_t35 = itut_t35 as *mut Dav1dITUTT35;
                                                memset(
                                                    ((*c).itut_t35).offset((*c).n_itut_t35 as isize)
                                                        as *mut core::ffi::c_void,
                                                    0,
                                                    ::core::mem::size_of::<Dav1dITUTT35>() as usize,
                                                );
                                                let mut itut_t35_ctx: *mut itut_t35_ctx_context =
                                                    0 as *mut itut_t35_ctx_context;
                                                if (*c).n_itut_t35 == 0 {
                                                    if !((*c).itut_t35_ref).is_null() as i32
                                                        as core::ffi::c_long
                                                        != 0
                                                    {
                                                        crate::platform::assertion(
                                                            (::core::mem::transmute::<
                                                                [u8; 17],
                                                                [core::ffi::c_char; 17],
                                                            >(
                                                                *b"dav1d_parse_obus\0"
                                                            ))
                                                            .as_ptr(),
                                                            b"obu.c\0" as *const u8
                                                                as *const core::ffi::c_char,
                                                            1474,
                                                            b"!c->itut_t35_ref\0" as *const u8
                                                                as *const core::ffi::c_char,
                                                        );
                                                    } else {
                                                    };
                                                    itut_t35_ctx = malloc(::core::mem::size_of::<
                                                        itut_t35_ctx_context,
                                                    >(
                                                    )
                                                        as usize)
                                                        as *mut itut_t35_ctx_context;
                                                    if itut_t35_ctx.is_null() {
                                                        current_block = 22;
                                                    } else {
                                                        (*c).itut_t35_ref = dav1d_ref_init(
                                                            &raw mut (*itut_t35_ctx).ref_0,
                                                            (*c).itut_t35
                                                                as *const core::ffi::c_void,
                                                            Some(dav1d_picture_free_itut_t35),
                                                            itut_t35_ctx as *mut core::ffi::c_void,
                                                            0,
                                                        );
                                                        current_block = 27;
                                                    }
                                                } else {
                                                    if !(!((*c).itut_t35_ref).is_null()
                                                        && crate::platform::atomic_load_seqcst(
                                                            &raw mut (*(*c).itut_t35_ref).ref_cnt
                                                                as *mut atomic_int,
                                                        ) == 1)
                                                        as i32
                                                        as core::ffi::c_long
                                                        != 0
                                                    {
                                                        crate::platform::assertion(
                                                            (::core::mem::transmute::<
                                                                [u8; 17],
                                                                [core::ffi::c_char; 17],
                                                            >(*b"dav1d_parse_obus\0"))
                                                                .as_ptr(),
                                                            b"obu.c\0" as *const u8 as *const core::ffi::c_char,
                                                            1480,
                                                            b"c->itut_t35_ref && atomic_load(&c->itut_t35_ref->ref_cnt) == 1\0"
                                                                as *const u8 as *const core::ffi::c_char,
                                                        );
                                                    } else {
                                                    };
                                                    itut_t35_ctx = (*(*c).itut_t35_ref).user_data
                                                        as *mut itut_t35_ctx_context;
                                                    (*(*c).itut_t35_ref).const_data = (*c).itut_t35
                                                        as *mut u8
                                                        as *const core::ffi::c_void;
                                                    current_block = 27;
                                                }
                                                match current_block {
                                                    22 => {}
                                                    _ => {
                                                        (*itut_t35_ctx).itut_t35 = (*c).itut_t35;
                                                        (*itut_t35_ctx).n_itut_t35 =
                                                            ((*c).n_itut_t35 + 1) as usize;
                                                        let itut_t35_metadata: *mut Dav1dITUTT35 =
                                                            &raw mut *((*c).itut_t35)
                                                                .offset((*c).n_itut_t35 as isize)
                                                                as *mut Dav1dITUTT35;
                                                        (*itut_t35_metadata).payload =
                                                            malloc(payload_size as usize)
                                                                as *mut u8;
                                                        if ((*itut_t35_metadata).payload).is_null()
                                                        {
                                                            current_block = 22;
                                                        } else {
                                                            (*itut_t35_metadata).country_code =
                                                                country_code as u8;
                                                            (*itut_t35_metadata)
                                                                .country_code_extension_byte =
                                                                country_code_extension_byte as u8;
                                                            (*itut_t35_metadata).payload_size =
                                                                payload_size as usize;
                                                            if !(gb.bits_left == 0) as i32
                                                                as core::ffi::c_long
                                                                != 0
                                                            {
                                                                crate::platform::assertion(
                                                                    (::core::mem::transmute::<
                                                                        [u8; 17],
                                                                        [core::ffi::c_char; 17],
                                                                    >(
                                                                        *b"dav1d_parse_obus\0"
                                                                    ))
                                                                    .as_ptr(),
                                                                    b"obu.c\0" as *const u8
                                                                        as *const core::ffi::c_char,
                                                                    1497,
                                                                    b"gb.bits_left == 0\0"
                                                                        as *const u8
                                                                        as *const core::ffi::c_char,
                                                                );
                                                            } else {
                                                            };
                                                            memcpy(
                                                                (*itut_t35_metadata).payload
                                                                    as *mut core::ffi::c_void,
                                                                gb.ptr as *const core::ffi::c_void,
                                                                payload_size as usize,
                                                            );
                                                            (*c).n_itut_t35 += 1;
                                                            current_block = 24;
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    3 | 5 => {
                                        current_block = 24;
                                    }
                                    _ => {
                                        if meta_type as u32 > 31 as u32 {
                                            dav1d_log(
                                                c,
                                                b"Unknown Metadata OBU type %d\n\0" as *const u8
                                                    as *const core::ffi::c_char,
                                                meta_type as u32,
                                            );
                                        }
                                        current_block = 24;
                                    }
                                }
                            }
                        }
                        2 => {
                            (*c).frame_flags = ::core::mem::transmute::<u32, PictureFlags>(
                                (*c).frame_flags as u32
                                    | PICTURE_FLAG_NEW_TEMPORAL_UNIT as i32 as u32,
                            );
                            current_block = 24;
                        }
                        15 => {
                            current_block = 24;
                        }
                        _ => {
                            dav1d_log(
                                c,
                                b"Unknown OBU type %d of size %td\n\0" as *const u8
                                    as *const core::ffi::c_char,
                                type_0 as u32,
                                (gb.ptr_end).offset_from(gb.ptr) as isize,
                            );
                            current_block = 24;
                        }
                    }
                    match current_block {
                        22 => {}
                        _ => {
                            match current_block {
                                25 => {
                                    if ((*c).seq_hdr).is_null() {
                                        current_block = 22;
                                    } else {
                                        if ((*c).frame_hdr_ref).is_null() {
                                            (*c).frame_hdr_ref = dav1d_ref_create_using_pool(
                                                (*c).frame_hdr_pool,
                                                ::core::mem::size_of::<Dav1dFrameHeader>() as usize,
                                            );
                                            if ((*c).frame_hdr_ref).is_null() {
                                                return -12 as isize;
                                            }
                                        }
                                        #[cfg(debug_assertions)]
                                        if (dav1d_ref_is_writable((*c).frame_hdr_ref) == 0) as i32
                                            as core::ffi::c_long
                                            != 0
                                        {
                                            crate::platform::assertion(
                                                (::core::mem::transmute::<
                                                    [u8; 17],
                                                    [core::ffi::c_char; 17],
                                                >(
                                                    *b"dav1d_parse_obus\0"
                                                ))
                                                .as_ptr(),
                                                b"obu.c\0" as *const u8 as *const core::ffi::c_char,
                                                1277,
                                                b"dav1d_ref_is_writable(c->frame_hdr_ref)\0"
                                                    as *const u8
                                                    as *const core::ffi::c_char,
                                            );
                                        } else {
                                        };
                                        (*c).frame_hdr =
                                            (*(*c).frame_hdr_ref).data as *mut Dav1dFrameHeader;
                                        memset(
                                            (*c).frame_hdr as *mut core::ffi::c_void,
                                            0,
                                            ::core::mem::size_of::<Dav1dFrameHeader>() as usize,
                                        );
                                        (*(*c).frame_hdr).temporal_id = temporal_id as u8;
                                        (*(*c).frame_hdr).spatial_id = spatial_id as u8;
                                        res = parse_frame_hdr(c, &raw mut gb);
                                        if res < 0 {
                                            (*c).frame_hdr = 0 as *mut Dav1dFrameHeader;
                                            current_block = 22;
                                        } else {
                                            let mut n: i32 = 0;
                                            while n < (*c).n_tile_data {
                                                dav1d_data_unref_internal(
                                                    &raw mut (*((*c).tile).offset(n as isize)).data,
                                                );
                                                n += 1;
                                            }
                                            (*c).n_tile_data = 0;
                                            (*c).n_tiles = 0;
                                            if type_0 as u32 != DAV1D_OBU_FRAME as i32 as u32 {
                                                if check_trailing_bits(
                                                    &raw mut gb,
                                                    (*c).strict_std_compliance,
                                                ) < 0
                                                {
                                                    (*c).frame_hdr = 0 as *mut Dav1dFrameHeader;
                                                    current_block = 22;
                                                } else {
                                                    current_block = 28;
                                                }
                                            } else {
                                                current_block = 28;
                                            }
                                            match current_block {
                                                22 => {}
                                                _ => {
                                                    if (*c).frame_size_limit != 0
                                                        && (*(*c).frame_hdr).width[1] as i64
                                                            * (*(*c).frame_hdr).height as i64
                                                            > (*c).frame_size_limit as i64
                                                    {
                                                        dav1d_log(
                                                            c,
                                                            b"Frame size %dx%d exceeds limit %u\n\0"
                                                                as *const u8
                                                                as *const core::ffi::c_char,
                                                            (*(*c).frame_hdr).width[1],
                                                            (*(*c).frame_hdr).height,
                                                            (*c).frame_size_limit,
                                                        );
                                                        (*c).frame_hdr = 0 as *mut Dav1dFrameHeader;
                                                        return -34 as isize;
                                                    }
                                                    if type_0 as u32
                                                        != DAV1D_OBU_FRAME as i32 as u32
                                                    {
                                                        current_block = 24;
                                                    } else if (*(*c).frame_hdr).show_existing_frame
                                                        != 0
                                                    {
                                                        (*c).frame_hdr = 0 as *mut Dav1dFrameHeader;
                                                        current_block = 22;
                                                    } else {
                                                        dav1d_bytealign_get_bits(&raw mut gb);
                                                        current_block = 26;
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                                _ => {}
                            }
                            match current_block {
                                22 => {}
                                _ => {
                                    match current_block {
                                        26 => {
                                            if ((*c).frame_hdr).is_null() {
                                                current_block = 22;
                                            } else {
                                                if (*c).n_tile_data_alloc < (*c).n_tile_data + 1 {
                                                    if (*c).n_tile_data + 1
                                                        > i32::MAX
                                                            / ::core::mem::size_of::<Dav1dTileGroup>(
                                                            )
                                                                as i32
                                                    {
                                                        current_block = 22;
                                                    } else {
                                                        let tile: *mut Dav1dTileGroup = realloc(
                                                            (*c).tile as *mut core::ffi::c_void,
                                                            (((*c).n_tile_data + 1) as usize)
                                                                .wrapping_mul(
                                                                    ::core::mem::size_of::<
                                                                        Dav1dTileGroup,
                                                                    >(
                                                                    )
                                                                        as usize,
                                                                ),
                                                        )
                                                            as *mut Dav1dTileGroup;
                                                        if tile.is_null() {
                                                            current_block = 22;
                                                        } else {
                                                            (*c).tile = tile;
                                                            memset(
                                                                ((*c).tile).offset(
                                                                    (*c).n_tile_data as isize,
                                                                )
                                                                    as *mut core::ffi::c_void,
                                                                0,
                                                                ::core::mem::size_of::<Dav1dTileGroup>(
                                                                )
                                                                    as usize,
                                                            );
                                                            (*c).n_tile_data_alloc =
                                                                (*c).n_tile_data + 1;
                                                            current_block = 29;
                                                        }
                                                    }
                                                } else {
                                                    current_block = 29;
                                                }
                                                match current_block {
                                                    22 => {}
                                                    _ => {
                                                        parse_tile_hdr(c, &raw mut gb);
                                                        dav1d_bytealign_get_bits(&raw mut gb);
                                                        if gb.error != 0 {
                                                            current_block = 22;
                                                        } else {
                                                            dav1d_data_ref(
                                                                &raw mut (*((*c).tile).offset(
                                                                    (*c).n_tile_data as isize,
                                                                ))
                                                                .data,
                                                                in_0,
                                                            );
                                                            let fresh0 = &raw mut (*((*c).tile)
                                                                .offset((*c).n_tile_data as isize))
                                                            .data
                                                            .data;
                                                            *fresh0 = gb.ptr;
                                                            (*((*c).tile).offset(
                                                                (*c).n_tile_data as isize,
                                                            ))
                                                            .data
                                                            .sz = (gb.ptr_end).offset_from(gb.ptr)
                                                                as isize
                                                                as usize;
                                                            if (*((*c).tile)
                                                                .offset((*c).n_tile_data as isize))
                                                            .start
                                                                > (*((*c).tile).offset(
                                                                    (*c).n_tile_data as isize,
                                                                ))
                                                                .end
                                                                || (*((*c).tile).offset(
                                                                    (*c).n_tile_data as isize,
                                                                ))
                                                                .start
                                                                    != (*c).n_tiles
                                                            {
                                                                let mut i_0: i32 = 0;
                                                                while i_0 <= (*c).n_tile_data {
                                                                    dav1d_data_unref_internal(
                                                                        &raw mut (*((*c).tile)
                                                                            .offset(i_0 as isize))
                                                                        .data,
                                                                    );
                                                                    i_0 += 1;
                                                                }
                                                                (*c).n_tile_data = 0;
                                                                (*c).n_tiles = 0;
                                                                current_block = 22;
                                                            } else {
                                                                (*c).n_tiles +=
                                                                    1 + (*((*c).tile).offset(
                                                                        (*c).n_tile_data as isize,
                                                                    ))
                                                                    .end - (*((*c).tile).offset(
                                                                        (*c).n_tile_data as isize,
                                                                    ))
                                                                    .start;
                                                                (*c).n_tile_data += 1;
                                                                current_block = 24;
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                        _ => {}
                                    }
                                    match current_block {
                                        22 => {}
                                        _ => {
                                            if !((*c).seq_hdr).is_null()
                                                && !((*c).frame_hdr).is_null()
                                            {
                                                if (*(*c).frame_hdr).show_existing_frame != 0 {
                                                    if ((*c).refs[(*(*c).frame_hdr)
                                                        .existing_frame_idx
                                                        as usize]
                                                        .p
                                                        .p
                                                        .frame_hdr)
                                                        .is_null()
                                                    {
                                                        current_block = 22;
                                                    } else {
                                                        match (*(*c).refs[(*(*c).frame_hdr)
                                                            .existing_frame_idx
                                                            as usize]
                                                            .p
                                                            .p
                                                            .frame_hdr)
                                                            .frame_type
                                                            as u32
                                                        {
                                                            1 | 3 => {
                                                                if (*c).decode_frame_type as u32
                                                                    > DAV1D_DECODEFRAMETYPE_REFERENCE as i32
                                                                        as u32
                                                                {
                                                                    current_block = 30;
                                                                } else {
                                                                    current_block = 31;
                                                                }
                                                            }
                                                            2 => {
                                                                if (*c).decode_frame_type as u32
                                                                    > DAV1D_DECODEFRAMETYPE_INTRA
                                                                        as i32
                                                                        as u32
                                                                {
                                                                    current_block = 30;
                                                                } else {
                                                                    current_block = 31;
                                                                }
                                                            }
                                                            _ => {
                                                                current_block = 31;
                                                            }
                                                        }
                                                        match current_block {
                                                            30 => {}
                                                            _ => {
                                                                if ((*c).refs[(*(*c).frame_hdr)
                                                                    .existing_frame_idx
                                                                    as usize]
                                                                    .p
                                                                    .p
                                                                    .data[0])
                                                                    .is_null()
                                                                {
                                                                    current_block = 22;
                                                                } else if (*c).strict_std_compliance
                                                                    != 0
                                                                    && (*c).refs[(*(*c).frame_hdr)
                                                                        .existing_frame_idx
                                                                        as usize]
                                                                        .p
                                                                        .showable
                                                                        == 0
                                                                {
                                                                    current_block = 22;
                                                                } else {
                                                                    if (*c).n_fc == 1 as u32 {
                                                                        dav1d_thread_picture_ref(
                                                                            &raw mut (*c).out,
                                                                            &raw mut (*((*c).refs)
                                                                                .as_mut_ptr()
                                                                                .offset((*(*c).frame_hdr).existing_frame_idx as isize))
                                                                                .p,
                                                                        );
                                                                        dav1d_picture_copy_props(
                                                                            &raw mut (*c).out.p,
                                                                            (*c).content_light,
                                                                            (*c).content_light_ref,
                                                                            (*c).mastering_display,
                                                                            (*c).mastering_display_ref,
                                                                            (*c).itut_t35,
                                                                            (*c).itut_t35_ref,
                                                                            (*c).n_itut_t35 as usize,
                                                                            &raw mut (*in_0).m,
                                                                        );
                                                                        dav1d_ref_dec(
                                                                            &raw mut (*c)
                                                                                .itut_t35_ref,
                                                                        );
                                                                        (*c).itut_t35 =
                                                                            0 as *mut Dav1dITUTT35;
                                                                        (*c).n_itut_t35 = 0;
                                                                        (*c).event_flags = ::core::mem::transmute::<
                                                                            u32,
                                                                            Dav1dEventFlags,
                                                                        >(
                                                                            (*c).event_flags as u32
                                                                                | dav1d_picture_get_event_flags(
                                                                                    &raw mut (*((*c).refs)
                                                                                        .as_mut_ptr()
                                                                                        .offset((*(*c).frame_hdr).existing_frame_idx as isize))
                                                                                        .p,
                                                                                ) as u32,
                                                                        );
                                                                    } else {
                                                                        pthread_mutex_lock(
                                                                            &raw mut (*c)
                                                                                .task_thread
                                                                                .lock,
                                                                        );
                                                                        let fresh1 =
                                                                            (*c).frame_thread.next;
                                                                        (*c).frame_thread.next =
                                                                            ((*c)
                                                                                .frame_thread
                                                                                .next)
                                                                                .wrapping_add(1);
                                                                        let next: u32 = fresh1;
                                                                        if (*c).frame_thread.next
                                                                            == (*c).n_fc
                                                                        {
                                                                            (*c).frame_thread
                                                                                .next = 0 as u32;
                                                                        }
                                                                        let f: *mut Dav1dFrameContext = &raw mut *((*c).fc)
                                                                            .offset(next as isize) as *mut Dav1dFrameContext;
                                                                        while (*f).n_tile_data > 0 {
                                                                            pthread_cond_wait(
                                                                                &raw mut (*f)
                                                                                    .task_thread
                                                                                    .cond,
                                                                                &raw mut (*(*f)
                                                                                    .task_thread
                                                                                    .ttd)
                                                                                    .lock,
                                                                            );
                                                                        }
                                                                        let out_delayed: *mut Dav1dThreadPicture = &raw mut *((*c)
                                                                            .frame_thread
                                                                            .out_delayed)
                                                                            .offset(next as isize) as *mut Dav1dThreadPicture;
                                                                        if !((*out_delayed).p.data[0])
                                                                            .is_null()
                                                                            || crate::platform::atomic_load_seqcst(
                                                                                &raw mut (*f).task_thread.error as *mut atomic_int,
                                                                            ) != 0
                                                                        {
                                                                            let mut first: u32 = crate::platform::atomic_load_seqcst(
                                                                                &raw mut (*c).task_thread.first,
                                                                            );
                                                                            if first.wrapping_add(1 as u32) < (*c).n_fc {
                                                                                crate::platform::atomic_xadd_seqcst(
                                                                                    &raw mut (*c).task_thread.first,
                                                                                    1 as u32,
                                                                                );
                                                                            } else {
                                                                                crate::platform::atomic_store_seqcst(
                                                                                    &raw mut (*c).task_thread.first,
                                                                                    0 as u32,
                                                                                );
                                                                            }
                                                                            let fresh2 = crate::platform::atomic_cxchg_seqcst_seqcst(
                                                                                &raw mut (*c).task_thread.reset_task_cur,
                                                                                *&raw mut first,
                                                                                (2147483647 as u32)
                                                                                    .wrapping_mul(2 as u32)
                                                                                    .wrapping_add(1 as u32),
                                                                            );
                                                                            *&raw mut first = fresh2.0;
                                                                            fresh2.1;
                                                                            if (*c).task_thread.cur != 0
                                                                                && (*c).task_thread.cur < (*c).n_fc
                                                                            {
                                                                                (*c).task_thread.cur = ((*c).task_thread.cur)
                                                                                    .wrapping_sub(1);
                                                                            }
                                                                        }
                                                                        let error: i32 =
                                                                            (*f).task_thread.retval;
                                                                        if error != 0 {
                                                                            (*c).cached_error =
                                                                                error;
                                                                            (*f).task_thread
                                                                                .retval = 0;
                                                                            dav1d_data_props_copy(
                                                                                &raw mut (*c).cached_error_props,
                                                                                &raw mut (*out_delayed).p.m,
                                                                            );
                                                                            dav1d_thread_picture_unref(out_delayed);
                                                                        } else if !((*out_delayed)
                                                                            .p
                                                                            .data[0])
                                                                            .is_null()
                                                                        {
                                                                            let progress: u32 = crate::platform::atomic_load_relaxed(
                                                                                &raw mut *((*out_delayed).progress)
                                                                                    .offset(1) as *mut atomic_uint,
                                                                            );
                                                                            if ((*out_delayed).visible != 0
                                                                                || (*c).output_invisible_frames != 0)
                                                                                && progress != FRAME_ERROR
                                                                            {
                                                                                dav1d_thread_picture_ref(&raw mut (*c).out, out_delayed);
                                                                                (*c).event_flags = ::core::mem::transmute::<
                                                                                    u32,
                                                                                    Dav1dEventFlags,
                                                                                >(
                                                                                    (*c).event_flags as u32
                                                                                        | dav1d_picture_get_event_flags(out_delayed)
                                                                                            as u32,
                                                                                );
                                                                            }
                                                                            dav1d_thread_picture_unref(out_delayed);
                                                                        }
                                                                        dav1d_thread_picture_ref(
                                                                            out_delayed,
                                                                            &raw mut (*((*c).refs)
                                                                                .as_mut_ptr()
                                                                                .offset((*(*c).frame_hdr).existing_frame_idx as isize))
                                                                                .p,
                                                                        );
                                                                        (*out_delayed).visible = 1;
                                                                        dav1d_picture_copy_props(
                                                                            &raw mut (*out_delayed).p,
                                                                            (*c).content_light,
                                                                            (*c).content_light_ref,
                                                                            (*c).mastering_display,
                                                                            (*c).mastering_display_ref,
                                                                            (*c).itut_t35,
                                                                            (*c).itut_t35_ref,
                                                                            (*c).n_itut_t35 as usize,
                                                                            &raw mut (*in_0).m,
                                                                        );
                                                                        dav1d_ref_dec(
                                                                            &raw mut (*c)
                                                                                .itut_t35_ref,
                                                                        );
                                                                        (*c).itut_t35 =
                                                                            0 as *mut Dav1dITUTT35;
                                                                        (*c).n_itut_t35 = 0;
                                                                        pthread_mutex_unlock(
                                                                            &raw mut (*c)
                                                                                .task_thread
                                                                                .lock,
                                                                        );
                                                                    }
                                                                    if (*(*c)
                                                                        .refs[(*(*c).frame_hdr).existing_frame_idx as usize]
                                                                        .p
                                                                        .p
                                                                        .frame_hdr)
                                                                        .frame_type as u32
                                                                        == DAV1D_FRAME_TYPE_KEY as i32
                                                                            as u32
                                                                    {
                                                                        let r: i32 = (*(*c).frame_hdr)
                                                                            .existing_frame_idx as i32;
                                                                        (*c).refs[r as usize].p.showable = 0;
                                                                        let mut i_2: i32 = 0;
                                                                        while i_2 < 8 {
                                                                            if !(i_2 == r) {
                                                                                if !((*c).refs[i_2 as usize].p.p.frame_hdr).is_null() {
                                                                                    dav1d_thread_picture_unref(
                                                                                        &raw mut (*((*c).refs).as_mut_ptr().offset(i_2 as isize)).p,
                                                                                    );
                                                                                }
                                                                                dav1d_thread_picture_ref(
                                                                                    &raw mut (*((*c).refs).as_mut_ptr().offset(i_2 as isize)).p,
                                                                                    &raw mut (*((*c).refs).as_mut_ptr().offset(r as isize)).p,
                                                                                );
                                                                                dav1d_cdf_thread_unref(
                                                                                    &raw mut *((*c).cdf).as_mut_ptr().offset(i_2 as isize),
                                                                                );
                                                                                dav1d_cdf_thread_ref(
                                                                                    &raw mut *((*c).cdf).as_mut_ptr().offset(i_2 as isize),
                                                                                    &raw mut *((*c).cdf).as_mut_ptr().offset(r as isize),
                                                                                );
                                                                                dav1d_ref_dec(
                                                                                    &raw mut (*((*c).refs).as_mut_ptr().offset(i_2 as isize)).segmap,
                                                                                );
                                                                                (*c).refs[i_2 as usize].segmap = (*c)
                                                                                    .refs[r as usize]
                                                                                    .segmap;
                                                                                if !((*c).refs[r as usize].segmap).is_null() {
                                                                                    dav1d_ref_inc((*c).refs[r as usize].segmap);
                                                                                }
                                                                                dav1d_ref_dec(
                                                                                    &raw mut (*((*c).refs).as_mut_ptr().offset(i_2 as isize)).refmvs,
                                                                                );
                                                                            }
                                                                            i_2 += 1;
                                                                        }
                                                                    }
                                                                    (*c).frame_hdr =
                                                                        0 as *mut Dav1dFrameHeader;
                                                                    current_block = 32;
                                                                }
                                                            }
                                                        }
                                                    }
                                                } else if (*c).n_tiles
                                                    == (*(*c).frame_hdr).tiling.cols as i32
                                                        * (*(*c).frame_hdr).tiling.rows as i32
                                                {
                                                    match (*(*c).frame_hdr).frame_type as u32 {
                                                        1 | 3 => {
                                                            if (*c).decode_frame_type as u32
                                                                > DAV1D_DECODEFRAMETYPE_REFERENCE as i32
                                                                    as u32
                                                                || (*c).decode_frame_type as u32
                                                                    == DAV1D_DECODEFRAMETYPE_REFERENCE as i32
                                                                        as u32
                                                                    && (*(*c).frame_hdr).refresh_frame_flags == 0
                                                            {
                                                                current_block = 30;
                                                            } else {
                                                                current_block = 33;
                                                            }
                                                        }
                                                        2 => {
                                                            if (*c).decode_frame_type as u32
                                                                > DAV1D_DECODEFRAMETYPE_INTRA as i32
                                                                    as u32
                                                                || (*c).decode_frame_type as u32
                                                                    == DAV1D_DECODEFRAMETYPE_REFERENCE as i32
                                                                        as u32
                                                                    && (*(*c).frame_hdr).refresh_frame_flags == 0
                                                            {
                                                                current_block = 30;
                                                            } else {
                                                                current_block = 33;
                                                            }
                                                        }
                                                        _ => {
                                                            current_block = 33;
                                                        }
                                                    }
                                                    match current_block {
                                                        30 => {}
                                                        _ => {
                                                            if (*c).n_tile_data == 0 {
                                                                current_block = 22;
                                                            } else {
                                                                res = dav1d_submit_frame(c);
                                                                if res < 0 {
                                                                    return res as isize;
                                                                }
                                                                if ((*c).n_tile_data != 0) as i32
                                                                    as core::ffi::c_long
                                                                    != 0
                                                                {
                                                                    crate::platform::assertion(
                                                                        (::core::mem::transmute::<
                                                                            [u8; 17],
                                                                            [core::ffi::c_char; 17],
                                                                        >(*b"dav1d_parse_obus\0"))
                                                                            .as_ptr(),
                                                                        b"obu.c\0" as *const u8 as *const core::ffi::c_char,
                                                                        1662,
                                                                        b"!c->n_tile_data\0" as *const u8
                                                                            as *const core::ffi::c_char,
                                                                    );
                                                                } else {
                                                                };
                                                                (*c).frame_hdr =
                                                                    0 as *mut Dav1dFrameHeader;
                                                                (*c).n_tiles = 0;
                                                                current_block = 32;
                                                            }
                                                        }
                                                    }
                                                } else {
                                                    current_block = 32;
                                                }
                                                match current_block {
                                                    22 => {}
                                                    32 => {}
                                                    _ => {
                                                        let mut i_3: i32 = 0;
                                                        while i_3 < 8 {
                                                            if (*(*c).frame_hdr).refresh_frame_flags
                                                                as i32
                                                                & 1 << i_3
                                                                != 0
                                                            {
                                                                dav1d_thread_picture_unref(
                                                                    &raw mut (*((*c).refs)
                                                                        .as_mut_ptr()
                                                                        .offset(i_3 as isize))
                                                                    .p,
                                                                );
                                                                (*c).refs[i_3 as usize]
                                                                    .p
                                                                    .p
                                                                    .frame_hdr = (*c).frame_hdr;
                                                                (*c).refs[i_3 as usize]
                                                                    .p
                                                                    .p
                                                                    .seq_hdr = (*c).seq_hdr;
                                                                (*c).refs[i_3 as usize]
                                                                    .p
                                                                    .p
                                                                    .frame_hdr_ref = (*c)
                                                                    .frame_hdr_ref
                                                                    as *mut Dav1dRef;
                                                                (*c).refs[i_3 as usize]
                                                                    .p
                                                                    .p
                                                                    .seq_hdr_ref = (*c).seq_hdr_ref
                                                                    as *mut Dav1dRef;
                                                                dav1d_ref_inc((*c).frame_hdr_ref);
                                                                dav1d_ref_inc((*c).seq_hdr_ref);
                                                            }
                                                            i_3 += 1;
                                                        }
                                                        dav1d_ref_dec(&raw mut (*c).frame_hdr_ref);
                                                        (*c).frame_hdr = 0 as *mut Dav1dFrameHeader;
                                                        (*c).n_tiles = 0;
                                                        return (gb.ptr_end)
                                                            .offset_from(gb.ptr_start)
                                                            as isize;
                                                    }
                                                }
                                            } else {
                                                current_block = 32;
                                            }
                                            match current_block {
                                                22 => {}
                                                _ => {
                                                    return (gb.ptr_end).offset_from(gb.ptr_start)
                                                        as isize;
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    dav1d_data_props_copy(&raw mut (*c).cached_error_props, &raw mut (*in_0).m);
    dav1d_log(
        c,
        if gb.error != 0 {
            b"Overrun in OBU bit buffer\n\0" as *const u8 as *const core::ffi::c_char
        } else {
            b"Error parsing OBU data\n\0" as *const u8 as *const core::ffi::c_char
        },
    );
    return -22 as isize;
}
