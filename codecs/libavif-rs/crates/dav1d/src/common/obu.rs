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

#![forbid(unsafe_code)]

use core::mem;
use core::ptr;

use crate::common::cdf::{dav1d_cdf_thread_ref, dav1d_cdf_thread_unref, CdfThreadContext};
use crate::common::data::dav1d_data_ref;
use crate::common::getbits::GetBits;
use crate::common::log::log;
use crate::common::mem::HeaderPool;
use crate::common::picture::{
    dav1d_picture_copy_props, dav1d_picture_get_event_flags, dav1d_thread_picture_ref,
    dav1d_thread_picture_unref, Metadata,
};
use crate::common::r#ref::Dav1dRef;
use crate::common::tables::dav1d_default_wm_params;
use crate::decoder::Logger;
use crate::platform::fault_fails;
use crate::types::*;

const DEFAULT_MODE_REF_DELTAS: Dav1dLoopfilterModeRefDeltas = Dav1dLoopfilterModeRefDeltas {
    mode_delta: [0, 0],
    ref_delta: [1, 0, 0, 0, -1, 0, -1, -1],
};

#[inline]
fn ulog2(v: u32) -> i32 {
    31 ^ (v.leading_zeros() as i32)
}

#[inline]
fn is_key_or_intra(frame_type: Dav1dFrameType) -> bool {
    (frame_type & 1) == 0
}

#[inline]
fn is_inter_or_switch(frame_type: Dav1dFrameType) -> bool {
    (frame_type & 1) != 0
}

#[inline]
fn get_poc_diff(order_hint_n_bits: i32, poc0: i32, poc1: i32) -> i32 {
    if order_hint_n_bits == 0 {
        return 0;
    }
    let mask = 1i32 << (order_hint_n_bits - 1);
    let diff = poc0 - poc1;
    (diff & (mask - 1)) - (diff & mask)
}

#[inline]
fn tile_log2(sz: i32, tgt: i32) -> i32 {
    let mut k = 0;
    while (sz << k) < tgt {
        k += 1;
    }
    k
}

#[inline]
fn ref_frame_hdr(refs: &[Dav1dContextRef; 8], idx: usize) -> Option<&Dav1dFrameHeader> {
    let pic = &refs[idx].p.p;
    debug_assert_eq!(pic.frame_hdr.is_null(), pic.frame_hdr_ref.is_none());
    pic.frame_hdr_ref.as_ref().map(Dav1dRef::as_frame_hdr)
}

fn same_sequence_ignoring_op_params(a: &Dav1dSequenceHeader, b: &Dav1dSequenceHeader) -> bool {
    let mut b_copy = *b;
    b_copy.operating_parameter_info = a.operating_parameter_info;
    *a == b_copy
}

fn check_trailing_bits(gb: &mut GetBits<'_>, strict_std_compliance: bool) -> Result<(), i32> {
    let trailing_one_bit = gb.get_bit();
    if gb.has_error() {
        return Err(-libc::EINVAL);
    }
    if !strict_std_compliance {
        return Ok(());
    }
    if trailing_one_bit == 0 || gb.state() != 0 {
        return Err(-libc::EINVAL);
    }
    if gb.remaining().iter().any(|&b| b != 0) {
        return Err(-libc::EINVAL);
    }
    Ok(())
}

#[inline(never)]
fn parse_seq_hdr(
    hdr: &mut Dav1dSequenceHeader,
    gb: &mut GetBits<'_>,
    strict_std_compliance: bool,
) -> Result<(), i32> {
    *hdr = Dav1dSequenceHeader::default();
    hdr.profile = gb.get_bits(3) as u8;
    if hdr.profile > 2 {
        return Err(-libc::EINVAL);
    }

    hdr.still_picture = gb.get_bit() as u8;
    hdr.reduced_still_picture_header = gb.get_bit() as u8;
    if hdr.reduced_still_picture_header != 0 && hdr.still_picture == 0 {
        return Err(-libc::EINVAL);
    }

    if hdr.reduced_still_picture_header != 0 {
        hdr.num_operating_points = 1;
        hdr.operating_points[0].major_level = gb.get_bits(3) as u8;
        hdr.operating_points[0].minor_level = gb.get_bits(2) as u8;
        hdr.operating_points[0].initial_display_delay = 10;
    } else {
        hdr.timing_info_present = gb.get_bit() as u8;
        if hdr.timing_info_present != 0 {
            hdr.num_units_in_tick = gb.get_bits(32);
            hdr.time_scale = gb.get_bits(32);
            if strict_std_compliance && (hdr.num_units_in_tick == 0 || hdr.time_scale == 0) {
                return Err(-libc::EINVAL);
            }
            hdr.equal_picture_interval = gb.get_bit() as u8;
            if hdr.equal_picture_interval != 0 {
                let num_ticks_per_picture = gb.get_vlc();
                if num_ticks_per_picture == u32::MAX {
                    return Err(-libc::EINVAL);
                }
                hdr.num_ticks_per_picture = num_ticks_per_picture + 1;
            }
            hdr.decoder_model_info_present = gb.get_bit() as u8;
            if hdr.decoder_model_info_present != 0 {
                hdr.encoder_decoder_buffer_delay_length = (gb.get_bits(5) + 1) as u8;
                hdr.num_units_in_decoding_tick = gb.get_bits(32);
                if strict_std_compliance && hdr.num_units_in_decoding_tick == 0 {
                    return Err(-libc::EINVAL);
                }
                hdr.buffer_removal_delay_length = (gb.get_bits(5) + 1) as u8;
                hdr.frame_presentation_delay_length = (gb.get_bits(5) + 1) as u8;
            }
        }

        hdr.display_model_info_present = gb.get_bit() as u8;
        hdr.num_operating_points = (gb.get_bits(5) + 1) as u8;
        for i in 0..usize::from(hdr.num_operating_points) {
            let op = &mut hdr.operating_points[i];
            op.idc = gb.get_bits(12) as u16;
            if op.idc != 0 && ((op.idc & 0xff) == 0 || (op.idc & 0xf00) == 0) {
                return Err(-libc::EINVAL);
            }
            op.major_level = (2 + gb.get_bits(3)) as u8;
            op.minor_level = gb.get_bits(2) as u8;
            if op.major_level > 3 {
                op.tier = gb.get_bit() as u8;
            }
            if hdr.decoder_model_info_present != 0 {
                op.decoder_model_param_present = gb.get_bit() as u8;
                if op.decoder_model_param_present != 0 {
                    let opi = &mut hdr.operating_parameter_info[i];
                    let delay_len = i32::from(hdr.encoder_decoder_buffer_delay_length);
                    opi.decoder_buffer_delay = gb.get_bits(delay_len);
                    opi.encoder_buffer_delay = gb.get_bits(delay_len);
                    opi.low_delay_mode = gb.get_bit() as u8;
                }
            }
            if hdr.display_model_info_present != 0 {
                op.display_model_param_present = gb.get_bit() as u8;
            }
            op.initial_display_delay = if op.display_model_param_present != 0 {
                (gb.get_bits(4) + 1) as u8
            } else {
                10
            };
        }
    }

    hdr.width_n_bits = (gb.get_bits(4) + 1) as u8;
    hdr.height_n_bits = (gb.get_bits(4) + 1) as u8;
    hdr.max_width = (gb.get_bits(i32::from(hdr.width_n_bits)) + 1) as i32;
    hdr.max_height = (gb.get_bits(i32::from(hdr.height_n_bits)) + 1) as i32;

    if hdr.reduced_still_picture_header == 0 {
        hdr.frame_id_numbers_present = gb.get_bit() as u8;
        if hdr.frame_id_numbers_present != 0 {
            hdr.delta_frame_id_n_bits = (gb.get_bits(4) + 2) as u8;
            hdr.frame_id_n_bits = (gb.get_bits(3) as u8) + hdr.delta_frame_id_n_bits + 1;
        }
    }

    hdr.sb128 = gb.get_bit() as u8;
    hdr.filter_intra = gb.get_bit() as u8;
    hdr.intra_edge_filter = gb.get_bit() as u8;
    if hdr.reduced_still_picture_header != 0 {
        hdr.screen_content_tools = DAV1D_ADAPTIVE;
        hdr.force_integer_mv = DAV1D_ADAPTIVE;
    } else {
        hdr.inter_intra = gb.get_bit() as u8;
        hdr.masked_compound = gb.get_bit() as u8;
        hdr.warped_motion = gb.get_bit() as u8;
        hdr.dual_filter = gb.get_bit() as u8;
        hdr.order_hint = gb.get_bit() as u8;
        if hdr.order_hint != 0 {
            hdr.jnt_comp = gb.get_bit() as u8;
            hdr.ref_frame_mvs = gb.get_bit() as u8;
        }
        hdr.screen_content_tools = if gb.get_bit() != 0 {
            DAV1D_ADAPTIVE
        } else {
            gb.get_bit()
        };
        hdr.force_integer_mv = if hdr.screen_content_tools != 0 {
            if gb.get_bit() != 0 {
                DAV1D_ADAPTIVE
            } else {
                gb.get_bit()
            }
        } else {
            DAV1D_ADAPTIVE
        };
        if hdr.order_hint != 0 {
            hdr.order_hint_n_bits = (gb.get_bits(3) + 1) as u8;
        }
    }

    hdr.super_res = gb.get_bit() as u8;
    hdr.cdef = gb.get_bit() as u8;
    hdr.restoration = gb.get_bit() as u8;

    hdr.hbd = gb.get_bit() as u8;
    if hdr.profile == 2 && hdr.hbd != 0 {
        hdr.hbd += gb.get_bit() as u8;
    }
    if hdr.profile != 1 {
        hdr.monochrome = gb.get_bit() as u8;
    }
    hdr.color_description_present = gb.get_bit() as u8;
    if hdr.color_description_present != 0 {
        hdr.pri = gb.get_bits(8);
        hdr.trc = gb.get_bits(8);
        hdr.mtrx = gb.get_bits(8);
    } else {
        hdr.pri = DAV1D_COLOR_PRI_UNKNOWN;
        hdr.trc = DAV1D_TRC_UNKNOWN;
        hdr.mtrx = DAV1D_MC_UNKNOWN;
    }

    if hdr.monochrome != 0 {
        hdr.color_range = gb.get_bit() as u8;
        hdr.layout = DAV1D_PIXEL_LAYOUT_I400;
        hdr.ss_hor = 1;
        hdr.ss_ver = 1;
        hdr.chr = DAV1D_CHR_UNKNOWN;
    } else if hdr.pri == DAV1D_COLOR_PRI_BT709
        && hdr.trc == DAV1D_TRC_SRGB
        && hdr.mtrx == DAV1D_MC_IDENTITY
    {
        hdr.layout = DAV1D_PIXEL_LAYOUT_I444;
        hdr.color_range = 1;
        if hdr.profile != 1 && !(hdr.profile == 2 && hdr.hbd == 2) {
            return Err(-libc::EINVAL);
        }
    } else {
        hdr.color_range = gb.get_bit() as u8;
        match hdr.profile {
            0 => {
                hdr.layout = DAV1D_PIXEL_LAYOUT_I420;
                hdr.ss_hor = 1;
                hdr.ss_ver = 1;
            }
            1 => {
                hdr.layout = DAV1D_PIXEL_LAYOUT_I444;
            }
            2 => {
                if hdr.hbd == 2 {
                    hdr.ss_hor = gb.get_bit() as u8;
                    if hdr.ss_hor != 0 {
                        hdr.ss_ver = gb.get_bit() as u8;
                    }
                } else {
                    hdr.ss_hor = 1;
                }
                hdr.layout = if hdr.ss_hor != 0 {
                    if hdr.ss_ver != 0 {
                        DAV1D_PIXEL_LAYOUT_I420
                    } else {
                        DAV1D_PIXEL_LAYOUT_I422
                    }
                } else {
                    DAV1D_PIXEL_LAYOUT_I444
                };
            }
            _ => {}
        }
        hdr.chr = if (hdr.ss_hor & hdr.ss_ver) != 0 {
            gb.get_bits(2)
        } else {
            DAV1D_CHR_UNKNOWN
        };
    }

    if strict_std_compliance
        && hdr.mtrx == DAV1D_MC_IDENTITY
        && hdr.layout != DAV1D_PIXEL_LAYOUT_I444
    {
        return Err(-libc::EINVAL);
    }
    if hdr.monochrome == 0 {
        hdr.separate_uv_delta_q = gb.get_bit() as u8;
    }
    hdr.film_grain_present = gb.get_bit() as u8;

    check_trailing_bits(gb, strict_std_compliance)
}

/// Parses the last AV1 sequence header in `data` and ignores other OBUs.
pub(crate) fn dav1d_parse_sequence_header(out: &mut Dav1dSequenceHeader, data: &[u8]) -> i32 {
    if data.is_empty() || data.len() > usize::MAX / 2 {
        return -libc::EINVAL;
    }
    let mut gb = GetBits::new(data);
    let mut res = -libc::ENOENT;

    while gb.pos() < gb.len() {
        gb.get_bit(); // obu_forbidden_bit
        let obu_type = gb.get_bits(4);
        let has_extension = gb.get_bit() as i32;
        let has_length_field = gb.get_bit();
        gb.get_bits(1 + 8 * has_extension); // reserved + optional extension

        let mut obu_end = gb.len();
        if has_length_field != 0 {
            let len = gb.get_uleb128() as usize;
            if len > gb.remaining().len() {
                return -libc::EINVAL;
            }
            obu_end = gb.pos() + len;
        }

        if obu_type == DAV1D_OBU_SEQ_HDR {
            if let Err(err) = parse_seq_hdr(out, &mut gb, false) {
                return err;
            }
            res = 0;
            if gb.pos() > obu_end {
                return -libc::EINVAL;
            }
            gb.bytealign();
        }

        if gb.has_error() {
            return -libc::EINVAL;
        }
        debug_assert!(gb.state() == 0 && gb.bits_left() == 0);
        gb.seek(obu_end);
    }

    res
}

fn read_super_res(seqhdr: &Dav1dSequenceHeader, hdr: &mut Dav1dFrameHeader, gb: &mut GetBits<'_>) {
    hdr.super_res.enabled = u8::from(seqhdr.super_res != 0 && gb.get_bit() != 0);
    if hdr.super_res.enabled != 0 {
        let d = (9 + gb.get_bits(3)) as i32;
        hdr.super_res.width_scale_denominator = d as u8;
        hdr.width[0] = ((hdr.width[1] * 8 + (d >> 1)) / d).max(hdr.width[1].min(16));
    } else {
        hdr.super_res.width_scale_denominator = 8;
        hdr.width[0] = hdr.width[1];
    }
}

fn read_frame_size(
    seqhdr: &Dav1dSequenceHeader,
    hdr: &mut Dav1dFrameHeader,
    refs: &[Dav1dContextRef; 8],
    gb: &mut GetBits<'_>,
    use_ref: bool,
) -> Result<(), i32> {
    if use_ref {
        for i in 0..7 {
            if gb.get_bit() != 0 {
                let ref_hdr = ref_frame_hdr(refs, hdr.refidx[i] as usize).ok_or(-1)?;
                hdr.width[1] = ref_hdr.width[1];
                hdr.height = ref_hdr.height;
                hdr.render_width = ref_hdr.render_width;
                hdr.render_height = ref_hdr.render_height;
                read_super_res(seqhdr, hdr, gb);
                return Ok(());
            }
        }
    }

    if hdr.frame_size_override != 0 {
        hdr.width[1] = (gb.get_bits(i32::from(seqhdr.width_n_bits)) + 1) as i32;
        hdr.height = (gb.get_bits(i32::from(seqhdr.height_n_bits)) + 1) as i32;
    } else {
        hdr.width[1] = seqhdr.max_width;
        hdr.height = seqhdr.max_height;
    }
    read_super_res(seqhdr, hdr, gb);
    hdr.have_render_size = gb.get_bit() as u8;
    if hdr.have_render_size != 0 {
        hdr.render_width = (gb.get_bits(16) + 1) as i32;
        hdr.render_height = (gb.get_bits(16) + 1) as i32;
    } else {
        hdr.render_width = hdr.width[1];
        hdr.render_height = hdr.height;
    }
    Ok(())
}

fn parse_frame_hdr_inner(
    seqhdr: &Dav1dSequenceHeader,
    hdr: &mut Dav1dFrameHeader,
    refs: &[Dav1dContextRef; 8],
    strict_std_compliance: bool,
    gb: &mut GetBits<'_>,
) -> Result<(), i32> {
    if seqhdr.reduced_still_picture_header == 0 {
        hdr.show_existing_frame = gb.get_bit() as u8;
    }
    if hdr.show_existing_frame != 0 {
        hdr.existing_frame_idx = gb.get_bits(3) as u8;
        if seqhdr.decoder_model_info_present != 0 && seqhdr.equal_picture_interval == 0 {
            hdr.frame_presentation_delay =
                gb.get_bits(i32::from(seqhdr.frame_presentation_delay_length));
        }
        if seqhdr.frame_id_numbers_present != 0 {
            hdr.frame_id = gb.get_bits(i32::from(seqhdr.frame_id_n_bits));
            let ref_hdr =
                ref_frame_hdr(refs, usize::from(hdr.existing_frame_idx)).ok_or(-libc::EINVAL)?;
            if ref_hdr.frame_id != hdr.frame_id {
                return Err(-libc::EINVAL);
            }
        }
        return Ok(());
    }

    if seqhdr.reduced_still_picture_header != 0 {
        hdr.frame_type = DAV1D_FRAME_TYPE_KEY;
        hdr.show_frame = 1;
    } else {
        hdr.frame_type = gb.get_bits(2);
        hdr.show_frame = gb.get_bit() as u8;
    }
    if hdr.show_frame != 0 {
        if seqhdr.decoder_model_info_present != 0 && seqhdr.equal_picture_interval == 0 {
            hdr.frame_presentation_delay =
                gb.get_bits(i32::from(seqhdr.frame_presentation_delay_length));
        }
        hdr.showable_frame = u8::from(hdr.frame_type != DAV1D_FRAME_TYPE_KEY);
    } else {
        hdr.showable_frame = gb.get_bit() as u8;
    }
    hdr.error_resilient_mode = u8::from(
        (hdr.frame_type == DAV1D_FRAME_TYPE_KEY && hdr.show_frame != 0)
            || hdr.frame_type == DAV1D_FRAME_TYPE_SWITCH
            || seqhdr.reduced_still_picture_header != 0
            || gb.get_bit() != 0,
    );
    hdr.disable_cdf_update = gb.get_bit() as u8;
    hdr.allow_screen_content_tools = if seqhdr.screen_content_tools == DAV1D_ADAPTIVE {
        gb.get_bit() as u8
    } else {
        seqhdr.screen_content_tools as u8
    };
    if hdr.allow_screen_content_tools != 0 {
        hdr.force_integer_mv = if seqhdr.force_integer_mv == DAV1D_ADAPTIVE {
            gb.get_bit() as u8
        } else {
            seqhdr.force_integer_mv as u8
        };
    }
    if is_key_or_intra(hdr.frame_type) {
        hdr.force_integer_mv = 1;
    }
    if seqhdr.frame_id_numbers_present != 0 {
        hdr.frame_id = gb.get_bits(i32::from(seqhdr.frame_id_n_bits));
    }
    if seqhdr.reduced_still_picture_header == 0 {
        hdr.frame_size_override = if hdr.frame_type == DAV1D_FRAME_TYPE_SWITCH {
            1
        } else {
            gb.get_bit() as u8
        };
    }
    if seqhdr.order_hint != 0 {
        hdr.frame_offset = gb.get_bits(i32::from(seqhdr.order_hint_n_bits)) as u8;
    }
    hdr.primary_ref_frame = if hdr.error_resilient_mode == 0 && is_inter_or_switch(hdr.frame_type) {
        gb.get_bits(3) as u8
    } else {
        DAV1D_PRIMARY_REF_NONE as u8
    };

    if seqhdr.decoder_model_info_present != 0 {
        hdr.buffer_removal_time_present = gb.get_bit() as u8;
        if hdr.buffer_removal_time_present != 0 {
            for i in 0..usize::from(seqhdr.num_operating_points) {
                let seqop = &seqhdr.operating_points[i];
                let op = &mut hdr.operating_points[i];
                if seqop.decoder_model_param_present != 0 {
                    let in_temporal_layer = (i32::from(seqop.idc) >> hdr.temporal_id) & 1;
                    let in_spatial_layer = (i32::from(seqop.idc) >> (hdr.spatial_id + 8)) & 1;
                    if seqop.idc == 0 || (in_temporal_layer != 0 && in_spatial_layer != 0) {
                        op.buffer_removal_time =
                            gb.get_bits(i32::from(seqhdr.buffer_removal_delay_length));
                    }
                }
            }
        }
    }

    if is_key_or_intra(hdr.frame_type) {
        hdr.refresh_frame_flags = if hdr.frame_type == DAV1D_FRAME_TYPE_KEY && hdr.show_frame != 0 {
            0xff
        } else {
            gb.get_bits(8) as u8
        };
        if hdr.refresh_frame_flags != 0xff
            && hdr.error_resilient_mode != 0
            && seqhdr.order_hint != 0
        {
            for _ in 0..8 {
                gb.get_bits(i32::from(seqhdr.order_hint_n_bits));
            }
        }
        if strict_std_compliance
            && hdr.frame_type == DAV1D_FRAME_TYPE_INTRA
            && hdr.refresh_frame_flags == 0xff
        {
            return Err(-libc::EINVAL);
        }
        read_frame_size(seqhdr, hdr, refs, gb, false).map_err(|_| -libc::EINVAL)?;
        if hdr.allow_screen_content_tools != 0 && hdr.super_res.enabled == 0 {
            hdr.allow_intrabc = gb.get_bit() as u8;
        }
    } else {
        hdr.refresh_frame_flags = if hdr.frame_type == DAV1D_FRAME_TYPE_SWITCH {
            0xff
        } else {
            gb.get_bits(8) as u8
        };
        if hdr.error_resilient_mode != 0 && seqhdr.order_hint != 0 {
            for _ in 0..8 {
                gb.get_bits(i32::from(seqhdr.order_hint_n_bits));
            }
        }
        if seqhdr.order_hint != 0 {
            hdr.frame_ref_short_signaling = gb.get_bit() as u8;
            if hdr.frame_ref_short_signaling != 0 {
                hdr.refidx[0] = gb.get_bits(3) as i8;
                hdr.refidx[1] = -1;
                hdr.refidx[2] = -1;
                hdr.refidx[3] = gb.get_bits(3) as i8;

                let mut frame_offset = [0i32; 8];
                let mut earliest_ref = -1i32;
                let mut earliest_offset = i32::MAX;
                for (i, slot) in frame_offset.iter_mut().enumerate() {
                    let refhdr = ref_frame_hdr(refs, i).ok_or(-libc::EINVAL)?;
                    let diff = get_poc_diff(
                        i32::from(seqhdr.order_hint_n_bits),
                        i32::from(refhdr.frame_offset),
                        i32::from(hdr.frame_offset),
                    );
                    *slot = diff;
                    if diff < earliest_offset {
                        earliest_offset = diff;
                        earliest_ref = i as i32;
                    }
                }
                frame_offset[hdr.refidx[0] as usize] = i32::MIN;
                frame_offset[hdr.refidx[3] as usize] = i32::MIN;
                debug_assert!(earliest_ref >= 0);

                let mut refidx = -1i32;
                let mut latest_offset = 0i32;
                for (i, &hint) in frame_offset.iter().enumerate() {
                    if hint >= latest_offset {
                        latest_offset = hint;
                        refidx = i as i32;
                    }
                }
                if refidx >= 0 {
                    frame_offset[refidx as usize] = i32::MIN;
                }
                hdr.refidx[6] = refidx as i8;

                for slot in &mut hdr.refidx[4..6] {
                    let mut earliest_u = u32::from(u8::MAX);
                    refidx = -1;
                    for (j, &off) in frame_offset.iter().enumerate() {
                        let hint = off as u32;
                        if hint < earliest_u {
                            earliest_u = hint;
                            refidx = j as i32;
                        }
                    }
                    if refidx >= 0 {
                        frame_offset[refidx as usize] = i32::MIN;
                    }
                    *slot = refidx as i8;
                }

                for slot in &mut hdr.refidx[1..7] {
                    refidx = i32::from(*slot);
                    if refidx < 0 {
                        let mut latest_u = !u32::from(u8::MAX);
                        for (j, &off) in frame_offset.iter().enumerate() {
                            let hint = off as u32;
                            if hint >= latest_u {
                                latest_u = hint;
                                refidx = j as i32;
                            }
                        }
                        if refidx >= 0 {
                            frame_offset[refidx as usize] = i32::MIN;
                        }
                        *slot = if refidx >= 0 {
                            refidx as i8
                        } else {
                            earliest_ref as i8
                        };
                    }
                }
            }
        }

        for i in 0..7 {
            if hdr.frame_ref_short_signaling == 0 {
                hdr.refidx[i] = gb.get_bits(3) as i8;
            }
            if seqhdr.frame_id_numbers_present != 0 {
                let delta_ref_frame_id = gb.get_bits(i32::from(seqhdr.delta_frame_id_n_bits)) + 1;
                let n = seqhdr.frame_id_n_bits;
                let ref_frame_id = hdr
                    .frame_id
                    .wrapping_add(1u32 << n)
                    .wrapping_sub(delta_ref_frame_id)
                    & ((1u32 << n) - 1);
                let ref_hdr = ref_frame_hdr(refs, hdr.refidx[i] as usize).ok_or(-libc::EINVAL)?;
                if ref_hdr.frame_id != ref_frame_id {
                    return Err(-libc::EINVAL);
                }
            }
        }

        let use_ref = hdr.error_resilient_mode == 0 && hdr.frame_size_override != 0;
        read_frame_size(seqhdr, hdr, refs, gb, use_ref).map_err(|_| -libc::EINVAL)?;
        if hdr.force_integer_mv == 0 {
            hdr.hp = gb.get_bit() as u8;
        }
        hdr.subpel_filter_mode = if gb.get_bit() != 0 {
            DAV1D_FILTER_SWITCHABLE
        } else {
            gb.get_bits(2)
        };
        hdr.switchable_motion_mode = gb.get_bit() as u8;
        if hdr.error_resilient_mode == 0
            && seqhdr.ref_frame_mvs != 0
            && seqhdr.order_hint != 0
            && is_inter_or_switch(hdr.frame_type)
        {
            hdr.use_ref_frame_mvs = gb.get_bit() as u8;
        }
    }

    if seqhdr.reduced_still_picture_header == 0 && hdr.disable_cdf_update == 0 {
        hdr.refresh_context = u8::from(gb.get_bit() == 0);
    }

    // Tile data
    hdr.tiling.uniform = gb.get_bit() as u8;
    let sbsz_min1 = (64 << seqhdr.sb128) - 1;
    let sbsz_log2 = 6 + i32::from(seqhdr.sb128);
    let sbw = (hdr.width[0] + sbsz_min1) >> sbsz_log2;
    let sbh = (hdr.height + sbsz_min1) >> sbsz_log2;
    let max_tile_width_sb = 4096 >> sbsz_log2;
    let max_tile_area_sb = (4096 * 2304) >> (2 * sbsz_log2);
    hdr.tiling.min_log2_cols = tile_log2(max_tile_width_sb, sbw) as u8;
    hdr.tiling.max_log2_cols = tile_log2(1, sbw.min(DAV1D_MAX_TILE_COLS)) as u8;
    hdr.tiling.max_log2_rows = tile_log2(1, sbh.min(DAV1D_MAX_TILE_ROWS)) as u8;
    let min_log2_tiles =
        tile_log2(max_tile_area_sb, sbw * sbh).max(i32::from(hdr.tiling.min_log2_cols));

    if hdr.tiling.uniform != 0 {
        hdr.tiling.log2_cols = hdr.tiling.min_log2_cols;
        while hdr.tiling.log2_cols < hdr.tiling.max_log2_cols && gb.get_bit() != 0 {
            hdr.tiling.log2_cols += 1;
        }
        let tile_w = 1 + ((sbw - 1) >> hdr.tiling.log2_cols);
        hdr.tiling.cols = 0;
        let mut sbx = 0;
        while sbx < sbw {
            hdr.tiling.col_start_sb[usize::from(hdr.tiling.cols)] = sbx as u16;
            sbx += tile_w;
            hdr.tiling.cols += 1;
        }
        hdr.tiling.min_log2_rows = (min_log2_tiles - i32::from(hdr.tiling.log2_cols)).max(0) as u8;
        hdr.tiling.log2_rows = hdr.tiling.min_log2_rows;
        while hdr.tiling.log2_rows < hdr.tiling.max_log2_rows && gb.get_bit() != 0 {
            hdr.tiling.log2_rows += 1;
        }
        let tile_h = 1 + ((sbh - 1) >> hdr.tiling.log2_rows);
        hdr.tiling.rows = 0;
        let mut sby = 0;
        while sby < sbh {
            hdr.tiling.row_start_sb[usize::from(hdr.tiling.rows)] = sby as u16;
            sby += tile_h;
            hdr.tiling.rows += 1;
        }
    } else {
        hdr.tiling.cols = 0;
        let mut widest_tile = 0;
        let mut max_tile_area = sbw * sbh;
        let mut sbx = 0;
        while sbx < sbw && i32::from(hdr.tiling.cols) < DAV1D_MAX_TILE_COLS {
            let tile_width_sb = (sbw - sbx).min(max_tile_width_sb);
            let tile_w = if tile_width_sb > 1 {
                (1 + gb.get_uniform(tile_width_sb as u32)) as i32
            } else {
                1
            };
            hdr.tiling.col_start_sb[usize::from(hdr.tiling.cols)] = sbx as u16;
            sbx += tile_w;
            widest_tile = widest_tile.max(tile_w);
            hdr.tiling.cols += 1;
        }
        hdr.tiling.log2_cols = tile_log2(1, i32::from(hdr.tiling.cols)) as u8;
        if min_log2_tiles != 0 {
            max_tile_area >>= min_log2_tiles + 1;
        }
        let max_tile_height_sb = (max_tile_area / widest_tile).max(1);
        hdr.tiling.rows = 0;
        let mut sby = 0;
        while sby < sbh && i32::from(hdr.tiling.rows) < DAV1D_MAX_TILE_ROWS {
            let tile_height_sb = (sbh - sby).min(max_tile_height_sb);
            let tile_h = if tile_height_sb > 1 {
                (1 + gb.get_uniform(tile_height_sb as u32)) as i32
            } else {
                1
            };
            hdr.tiling.row_start_sb[usize::from(hdr.tiling.rows)] = sby as u16;
            sby += tile_h;
            hdr.tiling.rows += 1;
        }
        hdr.tiling.log2_rows = tile_log2(1, i32::from(hdr.tiling.rows)) as u8;
    }

    hdr.tiling.col_start_sb[usize::from(hdr.tiling.cols)] = sbw as u16;
    hdr.tiling.row_start_sb[usize::from(hdr.tiling.rows)] = sbh as u16;
    if hdr.tiling.log2_cols != 0 || hdr.tiling.log2_rows != 0 {
        hdr.tiling.update =
            gb.get_bits(i32::from(hdr.tiling.log2_cols) + i32::from(hdr.tiling.log2_rows)) as u16;
        if i32::from(hdr.tiling.update) >= i32::from(hdr.tiling.cols) * i32::from(hdr.tiling.rows) {
            return Err(-libc::EINVAL);
        }
        hdr.tiling.n_bytes = (gb.get_bits(2) + 1) as u8;
    }

    // Quantization data
    hdr.quant.yac = gb.get_bits(8) as u8;
    if gb.get_bit() != 0 {
        hdr.quant.ydc_delta = gb.get_sbits(7) as i8;
    }
    if seqhdr.monochrome == 0 {
        let diff_uv_delta = seqhdr.separate_uv_delta_q != 0 && gb.get_bit() != 0;
        if gb.get_bit() != 0 {
            hdr.quant.udc_delta = gb.get_sbits(7) as i8;
        }
        if gb.get_bit() != 0 {
            hdr.quant.uac_delta = gb.get_sbits(7) as i8;
        }
        if diff_uv_delta {
            if gb.get_bit() != 0 {
                hdr.quant.vdc_delta = gb.get_sbits(7) as i8;
            }
            if gb.get_bit() != 0 {
                hdr.quant.vac_delta = gb.get_sbits(7) as i8;
            }
        } else {
            hdr.quant.vdc_delta = hdr.quant.udc_delta;
            hdr.quant.vac_delta = hdr.quant.uac_delta;
        }
    }
    hdr.quant.qm = gb.get_bit() as u8;
    if hdr.quant.qm != 0 {
        hdr.quant.qm_y = gb.get_bits(4) as u8;
        hdr.quant.qm_u = gb.get_bits(4) as u8;
        hdr.quant.qm_v = if seqhdr.separate_uv_delta_q != 0 {
            gb.get_bits(4) as u8
        } else {
            hdr.quant.qm_u
        };
    }

    // Segmentation data
    hdr.segmentation.enabled = gb.get_bit() as u8;
    if hdr.segmentation.enabled != 0 {
        if i32::from(hdr.primary_ref_frame) == DAV1D_PRIMARY_REF_NONE {
            hdr.segmentation.update_map = 1;
            hdr.segmentation.update_data = 1;
        } else {
            hdr.segmentation.update_map = gb.get_bit() as u8;
            if hdr.segmentation.update_map != 0 {
                hdr.segmentation.temporal = gb.get_bit() as u8;
            }
            hdr.segmentation.update_data = gb.get_bit() as u8;
        }

        if hdr.segmentation.update_data != 0 {
            hdr.segmentation.seg_data.last_active_segid = -1;
            for i in 0..(DAV1D_MAX_SEGMENTS as usize) {
                let seg = &mut hdr.segmentation.seg_data.d[i];
                if gb.get_bit() != 0 {
                    seg.delta_q = gb.get_sbits(9) as i16;
                    hdr.segmentation.seg_data.last_active_segid = i as i8;
                }
                if gb.get_bit() != 0 {
                    seg.delta_lf_y_v = gb.get_sbits(7) as i8;
                    hdr.segmentation.seg_data.last_active_segid = i as i8;
                }
                if gb.get_bit() != 0 {
                    seg.delta_lf_y_h = gb.get_sbits(7) as i8;
                    hdr.segmentation.seg_data.last_active_segid = i as i8;
                }
                if gb.get_bit() != 0 {
                    seg.delta_lf_u = gb.get_sbits(7) as i8;
                    hdr.segmentation.seg_data.last_active_segid = i as i8;
                }
                if gb.get_bit() != 0 {
                    seg.delta_lf_v = gb.get_sbits(7) as i8;
                    hdr.segmentation.seg_data.last_active_segid = i as i8;
                }
                if gb.get_bit() != 0 {
                    seg.ref_0 = gb.get_bits(3) as i8;
                    hdr.segmentation.seg_data.last_active_segid = i as i8;
                    hdr.segmentation.seg_data.preskip = 1;
                } else {
                    seg.ref_0 = -1;
                }
                seg.skip = gb.get_bit() as u8;
                if seg.skip != 0 {
                    hdr.segmentation.seg_data.last_active_segid = i as i8;
                    hdr.segmentation.seg_data.preskip = 1;
                }
                seg.globalmv = gb.get_bit() as u8;
                if seg.globalmv != 0 {
                    hdr.segmentation.seg_data.last_active_segid = i as i8;
                    hdr.segmentation.seg_data.preskip = 1;
                }
            }
        } else {
            debug_assert!(i32::from(hdr.primary_ref_frame) != DAV1D_PRIMARY_REF_NONE);
            let pri_ref = hdr.refidx[usize::from(hdr.primary_ref_frame)] as usize;
            let ref_hdr = ref_frame_hdr(refs, pri_ref).ok_or(-libc::EINVAL)?;
            hdr.segmentation.seg_data = ref_hdr.segmentation.seg_data;
        }
    } else {
        for seg in &mut hdr.segmentation.seg_data.d {
            seg.ref_0 = -1;
        }
    }

    // Delta q / lf
    if hdr.quant.yac != 0 {
        hdr.delta.q.present = gb.get_bit() as u8;
        if hdr.delta.q.present != 0 {
            hdr.delta.q.res_log2 = gb.get_bits(2) as u8;
            if hdr.allow_intrabc == 0 {
                hdr.delta.lf.present = gb.get_bit() as u8;
                if hdr.delta.lf.present != 0 {
                    hdr.delta.lf.res_log2 = gb.get_bits(2) as u8;
                    hdr.delta.lf.multi = gb.get_bit() as u8;
                }
            }
        }
    }

    // Derive lossless flags
    let delta_lossless = hdr.quant.ydc_delta == 0
        && hdr.quant.udc_delta == 0
        && hdr.quant.uac_delta == 0
        && hdr.quant.vdc_delta == 0
        && hdr.quant.vac_delta == 0;
    hdr.all_lossless = 1;
    for i in 0..(DAV1D_MAX_SEGMENTS as usize) {
        hdr.segmentation.qidx[i] = if hdr.segmentation.enabled != 0 {
            (i32::from(hdr.quant.yac) + i32::from(hdr.segmentation.seg_data.d[i].delta_q))
                .clamp(0, 255) as u8
        } else {
            hdr.quant.yac
        };
        hdr.segmentation.lossless[i] = u8::from(hdr.segmentation.qidx[i] == 0 && delta_lossless);
        hdr.all_lossless &= hdr.segmentation.lossless[i];
    }

    // Loopfilter
    if hdr.all_lossless != 0 || hdr.allow_intrabc != 0 {
        hdr.loopfilter.mode_ref_delta_enabled = 1;
        hdr.loopfilter.mode_ref_delta_update = 1;
        hdr.loopfilter.mode_ref_deltas = DEFAULT_MODE_REF_DELTAS;
    } else {
        hdr.loopfilter.level_y[0] = gb.get_bits(6) as u8;
        hdr.loopfilter.level_y[1] = gb.get_bits(6) as u8;
        if seqhdr.monochrome == 0
            && (hdr.loopfilter.level_y[0] != 0 || hdr.loopfilter.level_y[1] != 0)
        {
            hdr.loopfilter.level_u = gb.get_bits(6) as u8;
            hdr.loopfilter.level_v = gb.get_bits(6) as u8;
        }
        hdr.loopfilter.sharpness = gb.get_bits(3) as u8;

        if i32::from(hdr.primary_ref_frame) == DAV1D_PRIMARY_REF_NONE {
            hdr.loopfilter.mode_ref_deltas = DEFAULT_MODE_REF_DELTAS;
        } else {
            let pri_ref = hdr.refidx[usize::from(hdr.primary_ref_frame)] as usize;
            let ref_hdr = ref_frame_hdr(refs, pri_ref).ok_or(-libc::EINVAL)?;
            hdr.loopfilter.mode_ref_deltas = ref_hdr.loopfilter.mode_ref_deltas;
        }
        hdr.loopfilter.mode_ref_delta_enabled = gb.get_bit() as u8;
        if hdr.loopfilter.mode_ref_delta_enabled != 0 {
            hdr.loopfilter.mode_ref_delta_update = gb.get_bit() as u8;
            if hdr.loopfilter.mode_ref_delta_update != 0 {
                for delta in &mut hdr.loopfilter.mode_ref_deltas.ref_delta {
                    if gb.get_bit() != 0 {
                        *delta = gb.get_sbits(7) as i8;
                    }
                }
                for delta in &mut hdr.loopfilter.mode_ref_deltas.mode_delta {
                    if gb.get_bit() != 0 {
                        *delta = gb.get_sbits(7) as i8;
                    }
                }
            }
        }
    }

    // CDEF
    if hdr.all_lossless == 0 && seqhdr.cdef != 0 && hdr.allow_intrabc == 0 {
        hdr.cdef.damping = (gb.get_bits(2) + 3) as u8;
        hdr.cdef.n_bits = gb.get_bits(2) as u8;
        for i in 0..(1usize << hdr.cdef.n_bits) {
            hdr.cdef.y_strength[i] = gb.get_bits(6) as u8;
            if seqhdr.monochrome == 0 {
                hdr.cdef.uv_strength[i] = gb.get_bits(6) as u8;
            }
        }
    }

    // Loop restoration
    if (hdr.all_lossless == 0 || hdr.super_res.enabled != 0)
        && seqhdr.restoration != 0
        && hdr.allow_intrabc == 0
    {
        hdr.restoration.type_0[0] = gb.get_bits(2);
        if seqhdr.monochrome == 0 {
            hdr.restoration.type_0[1] = gb.get_bits(2);
            hdr.restoration.type_0[2] = gb.get_bits(2);
        }
        if hdr.restoration.type_0[0] != 0
            || hdr.restoration.type_0[1] != 0
            || hdr.restoration.type_0[2] != 0
        {
            hdr.restoration.unit_size[0] = 6 + seqhdr.sb128;
            if gb.get_bit() != 0 {
                hdr.restoration.unit_size[0] += 1;
                if seqhdr.sb128 == 0 {
                    hdr.restoration.unit_size[0] += gb.get_bit() as u8;
                }
            }
            hdr.restoration.unit_size[1] = hdr.restoration.unit_size[0];
            if (hdr.restoration.type_0[1] != 0 || hdr.restoration.type_0[2] != 0)
                && seqhdr.ss_hor == 1
                && seqhdr.ss_ver == 1
            {
                hdr.restoration.unit_size[1] -= gb.get_bit() as u8;
            }
        } else {
            hdr.restoration.unit_size[0] = 8;
        }
    }

    if hdr.all_lossless == 0 {
        hdr.txfm_mode = if gb.get_bit() != 0 {
            DAV1D_TX_SWITCHABLE
        } else {
            DAV1D_TX_LARGEST
        };
    }
    if is_inter_or_switch(hdr.frame_type) {
        hdr.switchable_comp_refs = gb.get_bit() as u8;
    }

    if hdr.switchable_comp_refs != 0 && is_inter_or_switch(hdr.frame_type) && seqhdr.order_hint != 0
    {
        let poc = i32::from(hdr.frame_offset);
        let oh_bits = i32::from(seqhdr.order_hint_n_bits);
        let mut off_before = -1i32;
        let mut off_after = -1i32;
        let mut off_before_idx = 0i32;
        let mut off_after_idx = 0i32;
        for (i, &ref_idx) in hdr.refidx.iter().enumerate() {
            let ref_hdr = ref_frame_hdr(refs, ref_idx as usize).ok_or(-libc::EINVAL)?;
            let refpoc = i32::from(ref_hdr.frame_offset);
            let diff = get_poc_diff(oh_bits, refpoc, poc);
            if diff > 0 {
                if off_after < 0 || get_poc_diff(oh_bits, off_after, refpoc) > 0 {
                    off_after = refpoc;
                    off_after_idx = i as i32;
                }
            } else if diff < 0 && (off_before < 0 || get_poc_diff(oh_bits, refpoc, off_before) > 0)
            {
                off_before = refpoc;
                off_before_idx = i as i32;
            }
        }

        if (off_before | off_after) >= 0 {
            hdr.skip_mode_refs[0] = off_before_idx.min(off_after_idx) as i8;
            hdr.skip_mode_refs[1] = off_before_idx.max(off_after_idx) as i8;
            hdr.skip_mode_allowed = 1;
        } else if off_before >= 0 {
            let mut off_before2 = -1i32;
            let mut off_before2_idx = 0i32;
            for (i, &ref_idx) in hdr.refidx.iter().enumerate() {
                let ref_hdr = ref_frame_hdr(refs, ref_idx as usize).ok_or(-libc::EINVAL)?;
                let refpoc = i32::from(ref_hdr.frame_offset);
                if get_poc_diff(oh_bits, refpoc, off_before) < 0
                    && (off_before2 < 0 || get_poc_diff(oh_bits, refpoc, off_before2) > 0)
                {
                    off_before2 = refpoc;
                    off_before2_idx = i as i32;
                }
            }
            if off_before2 >= 0 {
                hdr.skip_mode_refs[0] = off_before_idx.min(off_before2_idx) as i8;
                hdr.skip_mode_refs[1] = off_before_idx.max(off_before2_idx) as i8;
                hdr.skip_mode_allowed = 1;
            }
        }
    }

    if hdr.skip_mode_allowed != 0 {
        hdr.skip_mode_enabled = gb.get_bit() as u8;
    }
    if hdr.error_resilient_mode == 0
        && is_inter_or_switch(hdr.frame_type)
        && seqhdr.warped_motion != 0
    {
        hdr.warp_motion = gb.get_bit() as u8;
    }
    hdr.reduced_txtp_set = gb.get_bit() as u8;

    hdr.gmv.fill(dav1d_default_wm_params);
    if is_inter_or_switch(hdr.frame_type) {
        for i in 0..7 {
            let wm_type = if gb.get_bit() == 0 {
                DAV1D_WM_TYPE_IDENTITY
            } else if gb.get_bit() != 0 {
                DAV1D_WM_TYPE_ROT_ZOOM
            } else if gb.get_bit() != 0 {
                DAV1D_WM_TYPE_TRANSLATION
            } else {
                DAV1D_WM_TYPE_AFFINE
            };
            hdr.gmv[i].type_0 = wm_type;
            if wm_type == DAV1D_WM_TYPE_IDENTITY {
                continue;
            }

            let ref_gmv = if i32::from(hdr.primary_ref_frame) == DAV1D_PRIMARY_REF_NONE {
                &dav1d_default_wm_params
            } else {
                let pri_ref = hdr.refidx[usize::from(hdr.primary_ref_frame)] as usize;
                let ref_hdr = ref_frame_hdr(refs, pri_ref).ok_or(-libc::EINVAL)?;
                &ref_hdr.gmv[i]
            };
            let ref_mat = &ref_gmv.matrix;
            let mat = &mut hdr.gmv[i].matrix;
            let (bits, shift) = if wm_type >= DAV1D_WM_TYPE_ROT_ZOOM {
                mat[2] =
                    (1i32 << 16).wrapping_add(2i32.wrapping_mul(
                        gb.get_bits_subexp(ref_mat[2].wrapping_sub(1 << 16) >> 1, 12),
                    ));
                mat[3] = 2i32.wrapping_mul(gb.get_bits_subexp(ref_mat[3] >> 1, 12));
                (12u32, 10i32)
            } else {
                let no_hp = i32::from(hdr.hp == 0);
                ((9 - no_hp) as u32, 13 + no_hp)
            };

            if wm_type == DAV1D_WM_TYPE_AFFINE {
                mat[4] = 2i32.wrapping_mul(gb.get_bits_subexp(ref_mat[4] >> 1, 12));
                mat[5] =
                    (1i32 << 16).wrapping_add(2i32.wrapping_mul(
                        gb.get_bits_subexp(ref_mat[5].wrapping_sub(1 << 16) >> 1, 12),
                    ));
            } else {
                mat[4] = mat[3].wrapping_neg();
                mat[5] = mat[2];
            }

            mat[0] = gb
                .get_bits_subexp(ref_mat[0] >> shift, bits)
                .wrapping_mul(1i32 << shift);
            mat[1] = gb
                .get_bits_subexp(ref_mat[1] >> shift, bits)
                .wrapping_mul(1i32 << shift);
        }
    }

    // Film grain
    if seqhdr.film_grain_present != 0 && (hdr.show_frame != 0 || hdr.showable_frame != 0) {
        hdr.film_grain.present = gb.get_bit() as u8;
        if hdr.film_grain.present != 0 {
            let seed = gb.get_bits(16);
            hdr.film_grain.update =
                u8::from(hdr.frame_type != DAV1D_FRAME_TYPE_INTER || gb.get_bit() != 0);
            if hdr.film_grain.update == 0 {
                let refidx = gb.get_bits(3) as i8;
                if !hdr.refidx.contains(&refidx) {
                    return Err(-libc::EINVAL);
                }
                let ref_hdr = ref_frame_hdr(refs, refidx as usize).ok_or(-libc::EINVAL)?;
                hdr.film_grain.data = ref_hdr.film_grain.data;
                hdr.film_grain.data.seed = seed;
            } else {
                let fgd = &mut hdr.film_grain.data;
                fgd.seed = seed;
                fgd.num_y_points = gb.get_bits(4) as i32;
                if fgd.num_y_points > 14 {
                    return Err(-libc::EINVAL);
                }
                for i in 0..(fgd.num_y_points as usize) {
                    fgd.y_points[i][0] = gb.get_bits(8) as u8;
                    if i != 0 && fgd.y_points[i - 1][0] >= fgd.y_points[i][0] {
                        return Err(-libc::EINVAL);
                    }
                    fgd.y_points[i][1] = gb.get_bits(8) as u8;
                }

                if seqhdr.monochrome == 0 {
                    fgd.chroma_scaling_from_luma = gb.get_bit() as i32;
                }
                if seqhdr.monochrome != 0
                    || fgd.chroma_scaling_from_luma != 0
                    || (seqhdr.ss_ver == 1 && seqhdr.ss_hor == 1 && fgd.num_y_points == 0)
                {
                    fgd.num_uv_points = [0, 0];
                } else {
                    for pl in 0..2 {
                        fgd.num_uv_points[pl] = gb.get_bits(4) as i32;
                        if fgd.num_uv_points[pl] > 10 {
                            return Err(-libc::EINVAL);
                        }
                        for i in 0..(fgd.num_uv_points[pl] as usize) {
                            fgd.uv_points[pl][i][0] = gb.get_bits(8) as u8;
                            if i != 0 && fgd.uv_points[pl][i - 1][0] >= fgd.uv_points[pl][i][0] {
                                return Err(-libc::EINVAL);
                            }
                            fgd.uv_points[pl][i][1] = gb.get_bits(8) as u8;
                        }
                    }
                }

                if seqhdr.ss_hor == 1
                    && seqhdr.ss_ver == 1
                    && (fgd.num_uv_points[0] != 0) != (fgd.num_uv_points[1] != 0)
                {
                    return Err(-libc::EINVAL);
                }

                fgd.scaling_shift = (gb.get_bits(2) + 8) as i32;
                fgd.ar_coeff_lag = gb.get_bits(2) as i32;
                let num_y_pos = (2 * fgd.ar_coeff_lag * (fgd.ar_coeff_lag + 1)) as usize;
                if fgd.num_y_points != 0 {
                    for coeff in &mut fgd.ar_coeffs_y[..num_y_pos] {
                        *coeff = gb.get_bits(8).wrapping_sub(128) as i8;
                    }
                }
                for pl in 0..2 {
                    if fgd.num_uv_points[pl] != 0 || fgd.chroma_scaling_from_luma != 0 {
                        let num_uv_pos = num_y_pos + usize::from(fgd.num_y_points != 0);
                        for coeff in &mut fgd.ar_coeffs_uv[pl][..num_uv_pos] {
                            *coeff = gb.get_bits(8).wrapping_sub(128) as i8;
                        }
                        if fgd.num_y_points == 0 {
                            fgd.ar_coeffs_uv[pl][num_uv_pos] = 0;
                        }
                    }
                }
                fgd.ar_coeff_shift = u64::from(gb.get_bits(2) + 6);
                fgd.grain_scale_shift = gb.get_bits(2) as i32;
                for pl in 0..2 {
                    if fgd.num_uv_points[pl] != 0 {
                        fgd.uv_mult[pl] = (gb.get_bits(8) as i32) - 128;
                        fgd.uv_luma_mult[pl] = (gb.get_bits(8) as i32) - 128;
                        fgd.uv_offset[pl] = (gb.get_bits(9) as i32) - 256;
                    }
                }
                fgd.overlap_flag = gb.get_bit() as i32;
                fgd.clip_to_restricted_range = gb.get_bit() as i32;
            }
        }
    }

    Ok(())
}

fn parse_frame_hdr(
    seqhdr: &Dav1dSequenceHeader,
    hdr: &mut Dav1dFrameHeader,
    refs: &[Dav1dContextRef; 8],
    strict_std_compliance: bool,
    logger: Option<&Logger>,
    gb: &mut GetBits<'_>,
) -> Result<(), i32> {
    if let Err(err) = parse_frame_hdr_inner(seqhdr, hdr, refs, strict_std_compliance, gb) {
        log(logger, format_args!("Error parsing frame header\n"));
        return Err(err);
    }
    Ok(())
}

fn parse_tile_hdr(frame_hdr: &Dav1dFrameHeader, gb: &mut GetBits<'_>) -> (i32, i32) {
    let n_tiles = i32::from(frame_hdr.tiling.cols) * i32::from(frame_hdr.tiling.rows);
    let have_tile_pos = n_tiles > 1 && gb.get_bit() != 0;
    if have_tile_pos {
        let n_bits = i32::from(frame_hdr.tiling.log2_cols) + i32::from(frame_hdr.tiling.log2_rows);
        let start = gb.get_bits(n_bits) as i32;
        let end = gb.get_bits(n_bits) as i32;
        (start, end)
    } else {
        (0, n_tiles - 1)
    }
}

struct ObuHeader {
    obu_type: Dav1dObuType,
    has_extension: bool,
    temporal_id: u8,
    spatial_id: u8,
}

fn parse_obu_header(gb: &mut GetBits<'_>, strict_std_compliance: bool) -> Result<ObuHeader, i32> {
    let obu_forbidden_bit = gb.get_bit();
    if strict_std_compliance && obu_forbidden_bit != 0 {
        return Err(-libc::EINVAL);
    }
    let obu_type = gb.get_bits(4);
    let has_extension = gb.get_bit() != 0;
    let has_length_field = gb.get_bit() != 0;
    gb.get_bit(); // reserved

    let (temporal_id, spatial_id) = if has_extension {
        let tid = gb.get_bits(3) as u8;
        let sid = gb.get_bits(2) as u8;
        gb.get_bits(3); // reserved
        (tid, sid)
    } else {
        (0, 0)
    };

    if has_length_field {
        let len = gb.get_uleb128() as usize;
        if !gb.truncate_remaining(len) {
            return Err(-libc::EINVAL);
        }
    }
    if gb.has_error() {
        return Err(-libc::EINVAL);
    }
    debug_assert!(gb.bits_left() == 0);

    Ok(ObuHeader {
        obu_type,
        has_extension,
        temporal_id,
        spatial_id,
    })
}

/// Narrowly borrowed non-scheduler fields of `Dav1dContext` used by [`dav1d_parse_obus`].
///
/// Projecting only these fields avoids forming `&Dav1dContext` or `&mut Dav1dContext`
/// across `task_thread`, which live worker threads may access concurrently.
pub(crate) struct ObuContext<'a> {
    pub strict_std_compliance: bool,
    pub operating_point: i32,
    pub frame_size_limit: u32,
    pub decode_frame_type: Dav1dDecodeFrameType,
    pub logger: Option<&'a Logger>,
    pub operating_point_idc: &'a mut u32,
    pub max_spatial_id: &'a mut i32,
    pub seq_hdr_pool: Option<&'a HeaderPool<Dav1dSequenceHeader>>,
    pub seq_hdr_ref: &'a mut Option<Dav1dRef>,
    pub seq_hdr: &'a mut *mut Dav1dSequenceHeader,
    pub frame_hdr_pool: Option<&'a HeaderPool<Dav1dFrameHeader>>,
    pub frame_hdr_ref: &'a mut Option<Dav1dRef>,
    pub frame_hdr: &'a mut *mut Dav1dFrameHeader,
    pub content_light_ref: &'a mut Option<Dav1dRef>,
    pub content_light: &'a mut *mut Dav1dContentLightLevel,
    pub mastering_display_ref: &'a mut Option<Dav1dRef>,
    pub mastering_display: &'a mut *mut Dav1dMasteringDisplay,
    pub itut_t35_ref: &'a mut Option<Dav1dRef>,
    pub tile: &'a mut Option<Vec<Dav1dTileGroup>>,
    pub n_tiles: &'a mut i32,
    pub refs: &'a mut [Dav1dContextRef; 8],
    pub cdf: &'a mut [CdfThreadContext; 8],
    pub out: &'a mut Dav1dThreadPicture,
    pub frame_flags: &'a mut PictureFlags,
    pub event_flags: &'a mut Dav1dEventFlags,
    pub cached_error_timestamp: &'a mut i64,
}

/// Outcome of parsing a single OBU from the input stream.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum ObuOutcome {
    /// Consumed `usize` bytes; no frame needs to be submitted yet (or a frame was skipped or
    /// output via `show_existing_frame`).
    Consumed(usize),
    /// Consumed `usize` bytes and collected all tiles for a frame; caller must invoke
    /// `dav1d_submit_frame`.
    SubmitFrame(usize),
}

enum ParseError {
    /// Invalid bitstream / malformed OBU: records `cached_error_timestamp` and logs.
    Invalid,
    /// Immediate error returned without overwriting `cached_error_timestamp` (`-ENOMEM`, `-ERANGE`).
    Immediate(i32),
}

fn parse_metadata(ctx: &mut ObuContext<'_>, gb: &mut GetBits<'_>) -> Result<(), ParseError> {
    let meta_type: ObuMetaType = gb.get_uleb128();
    if gb.has_error() {
        return Err(ParseError::Invalid);
    }

    match meta_type {
        OBU_META_HDR_CLL => {
            let cll = Dav1dContentLightLevel {
                max_content_light_level: gb.get_bits(16) as u16,
                max_frame_average_light_level: gb.get_bits(16) as u16,
            };
            if check_trailing_bits(gb, ctx.strict_std_compliance).is_err() {
                return Err(ParseError::Invalid);
            }
            let Some(ref_cll) = Dav1dRef::create_content_light(cll) else {
                return Err(ParseError::Immediate(-libc::ENOMEM));
            };
            *ctx.content_light = ref_cll.as_content_light_ptr();
            *ctx.content_light_ref = Some(ref_cll);
            Ok(())
        }
        OBU_META_HDR_MDCV => {
            let mut mdcv = Dav1dMasteringDisplay::default();
            for primary in &mut mdcv.primaries {
                primary[0] = gb.get_bits(16) as u16;
                primary[1] = gb.get_bits(16) as u16;
            }
            mdcv.white_point[0] = gb.get_bits(16) as u16;
            mdcv.white_point[1] = gb.get_bits(16) as u16;
            mdcv.max_luminance = gb.get_bits(32);
            mdcv.min_luminance = gb.get_bits(32);
            if check_trailing_bits(gb, ctx.strict_std_compliance).is_err() {
                return Err(ParseError::Invalid);
            }
            let Some(ref_mdcv) = Dav1dRef::create_mastering_display(mdcv) else {
                return Err(ParseError::Immediate(-libc::ENOMEM));
            };
            *ctx.mastering_display = ref_mdcv.as_mastering_display_ptr();
            *ctx.mastering_display_ref = Some(ref_mdcv);
            Ok(())
        }
        OBU_META_ITUT_T35 => {
            let rem = gb.remaining();
            let mut payload_size = rem.len() as isize;
            while payload_size > 0 && rem[(payload_size - 1) as usize] == 0 {
                payload_size -= 1;
            }
            payload_size -= 1; // trailing_one_bit + trailing_zero_bit x 7

            let mut country_code_extension_byte = 0u8;
            let country_code = gb.get_bits(8) as u8;
            payload_size -= 1;
            if country_code == 0xff {
                country_code_extension_byte = gb.get_bits(8) as u8;
                payload_size -= 1;
            }

            let rem_after = gb.remaining();
            if payload_size <= 0
                || (payload_size as usize) >= rem_after.len()
                || rem_after[payload_size as usize] != 0x80
            {
                log(
                    ctx.logger,
                    format_args!("Malformed ITU-T T.35 metadata message format\n"),
                );
                return Ok(());
            }

            debug_assert!(gb.bits_left() == 0);
            let payload = &rem_after[..payload_size as usize];
            match Dav1dRef::push_itut_t35(
                ctx.itut_t35_ref,
                country_code,
                country_code_extension_byte,
                payload,
            ) {
                Ok(()) => Ok(()),
                Err(err) if err == -libc::ENOMEM => Err(ParseError::Immediate(err)),
                Err(_) => Err(ParseError::Invalid),
            }
        }
        OBU_META_SCALABILITY | OBU_META_TIMECODE => Ok(()),
        _ => {
            if meta_type > 31 {
                log(
                    ctx.logger,
                    format_args!("Unknown Metadata OBU type {}\n", meta_type as i32),
                );
            }
            Ok(())
        }
    }
}

fn parse_tile_group(
    ctx: &mut ObuContext<'_>,
    gb: &mut GetBits<'_>,
    in_data: &Dav1dData,
) -> Result<(), ParseError> {
    if ctx.frame_hdr.is_null() {
        return Err(ParseError::Invalid);
    }
    const MAX_TILE_GROUPS: usize = (i32::MAX as usize) / mem::size_of::<Dav1dTileGroup>();
    let tiles = ctx.tile.get_or_insert_with(Vec::new);
    if tiles.len() >= MAX_TILE_GROUPS {
        return Err(ParseError::Invalid);
    }
    if tiles.len() == tiles.capacity() && (fault_fails() || tiles.try_reserve(1).is_err()) {
        return Err(ParseError::Immediate(-libc::ENOMEM));
    }

    let frame_hdr = ctx
        .frame_hdr_ref
        .as_ref()
        .expect("active frame_hdr must have frame_hdr_ref")
        .as_frame_hdr();
    let (start, end) = parse_tile_hdr(frame_hdr, gb);
    gb.bytealign();
    if gb.has_error() {
        return Err(ParseError::Invalid);
    }

    if start > end || start != *ctx.n_tiles {
        tiles.clear();
        *ctx.n_tiles = 0;
        return Err(ParseError::Invalid);
    }

    let mut tile_data = Dav1dData::EMPTY;
    dav1d_data_ref(&mut tile_data, in_data);
    tile_data.data = in_data.data.wrapping_add(gb.pos());
    tile_data.sz = gb.remaining().len();
    tiles.push(Dav1dTileGroup {
        data: tile_data,
        start,
        end,
    });
    *ctx.n_tiles += 1 + end - start;
    Ok(())
}

fn skip_frame(ctx: &mut ObuContext<'_>) {
    let refresh_frame_flags = ctx
        .frame_hdr_ref
        .as_ref()
        .expect("active frame_hdr must have frame_hdr_ref")
        .as_frame_hdr()
        .refresh_frame_flags;
    for i in 0..8 {
        if (refresh_frame_flags & (1 << i)) != 0 {
            dav1d_thread_picture_unref(&mut ctx.refs[i].p);
            ctx.refs[i].p.p.frame_hdr = *ctx.frame_hdr;
            ctx.refs[i].p.p.seq_hdr = *ctx.seq_hdr;
            ctx.refs[i].p.p.frame_hdr_ref = ctx.frame_hdr_ref.clone();
            ctx.refs[i].p.p.seq_hdr_ref = ctx.seq_hdr_ref.clone();
        }
    }
    *ctx.frame_hdr_ref = None;
    *ctx.frame_hdr = ptr::null_mut();
    if let Some(tiles) = ctx.tile.as_mut() {
        tiles.clear();
    }
    *ctx.n_tiles = 0;
}

fn parse_obus_inner(
    ctx: &mut ObuContext<'_>,
    gb: &mut GetBits<'_>,
    in_data: &Dav1dData,
) -> Result<ObuOutcome, ParseError> {
    let header =
        parse_obu_header(gb, ctx.strict_std_compliance).map_err(|_| ParseError::Invalid)?;

    // Skip OBU not belonging to the selected temporal/spatial layer.
    if header.obu_type != DAV1D_OBU_SEQ_HDR
        && header.obu_type != DAV1D_OBU_TD
        && header.has_extension
        && *ctx.operating_point_idc != 0
    {
        let in_temporal_layer = (*ctx.operating_point_idc >> header.temporal_id) & 1;
        let in_spatial_layer = (*ctx.operating_point_idc >> (u32::from(header.spatial_id) + 8)) & 1;
        if in_temporal_layer == 0 || in_spatial_layer == 0 {
            return Ok(ObuOutcome::Consumed(gb.len()));
        }
    }

    match header.obu_type {
        DAV1D_OBU_SEQ_HDR => {
            let Some(mut ref_seq) = ctx.seq_hdr_pool.and_then(Dav1dRef::create_seq_hdr) else {
                return Err(ParseError::Immediate(-libc::ENOMEM));
            };
            {
                let seq_hdr = ref_seq
                    .as_seq_hdr_mut()
                    .expect("freshly created sequence header ref is unique");
                if parse_seq_hdr(seq_hdr, gb, ctx.strict_std_compliance).is_err() {
                    log(ctx.logger, format_args!("Error parsing sequence header\n"));
                    return Err(ParseError::Invalid);
                }
            }

            let new_seq = ref_seq.as_seq_hdr();
            let op_idx = if ctx.operating_point < i32::from(new_seq.num_operating_points) {
                ctx.operating_point as usize
            } else {
                0
            };
            *ctx.operating_point_idc = u32::from(new_seq.operating_points[op_idx].idc);
            let spatial_mask = *ctx.operating_point_idc >> 8;
            *ctx.max_spatial_id = if spatial_mask != 0 {
                ulog2(spatial_mask)
            } else {
                0
            };

            match ctx.seq_hdr_ref.as_ref() {
                None => {
                    *ctx.frame_hdr = ptr::null_mut();
                    *ctx.frame_flags |= PICTURE_FLAG_NEW_SEQUENCE;
                }
                Some(old_ref)
                    if !same_sequence_ignoring_op_params(new_seq, old_ref.as_seq_hdr()) =>
                {
                    *ctx.frame_hdr = ptr::null_mut();
                    *ctx.mastering_display = ptr::null_mut();
                    *ctx.content_light = ptr::null_mut();
                    *ctx.mastering_display_ref = None;
                    *ctx.content_light_ref = None;
                    for i in 0..8 {
                        if !ctx.refs[i].p.p.frame_hdr.is_null() {
                            dav1d_thread_picture_unref(&mut ctx.refs[i].p);
                        }
                        ctx.refs[i].segmap = None;
                        ctx.refs[i].refmvs = None;
                        dav1d_cdf_thread_unref(&mut ctx.cdf[i]);
                    }
                    *ctx.frame_flags |= PICTURE_FLAG_NEW_SEQUENCE;
                }
                Some(old_ref)
                    if new_seq.operating_parameter_info
                        != old_ref.as_seq_hdr().operating_parameter_info =>
                {
                    *ctx.frame_flags |= PICTURE_FLAG_NEW_OP_PARAMS_INFO;
                }
                Some(_) => {}
            }

            *ctx.seq_hdr = ref_seq.as_seq_hdr_ptr();
            *ctx.seq_hdr_ref = Some(ref_seq);
        }
        DAV1D_OBU_REDUNDANT_FRAME_HDR if !ctx.frame_hdr.is_null() => {}
        DAV1D_OBU_REDUNDANT_FRAME_HDR | DAV1D_OBU_FRAME_HDR | DAV1D_OBU_FRAME => {
            let Some(seq_ref) = ctx.seq_hdr_ref.as_ref() else {
                return Err(ParseError::Invalid);
            };
            if ctx.frame_hdr_ref.is_none() {
                let Some(ref_fh) = ctx.frame_hdr_pool.and_then(Dav1dRef::create_frame_hdr) else {
                    return Err(ParseError::Immediate(-libc::ENOMEM));
                };
                *ctx.frame_hdr_ref = Some(ref_fh);
            }

            let frame_hdr_ref = ctx.frame_hdr_ref.as_mut().unwrap();
            debug_assert!(frame_hdr_ref.is_unique());
            let (width1, height, show_existing_frame) = {
                let hdr = frame_hdr_ref
                    .as_frame_hdr_mut()
                    .expect("context frame_hdr_ref must be unique");
                *hdr = Dav1dFrameHeader::default();
                hdr.temporal_id = header.temporal_id;
                hdr.spatial_id = header.spatial_id;
                if parse_frame_hdr(
                    seq_ref.as_seq_hdr(),
                    hdr,
                    ctx.refs,
                    ctx.strict_std_compliance,
                    ctx.logger,
                    gb,
                )
                .is_err()
                {
                    *ctx.frame_hdr = ptr::null_mut();
                    return Err(ParseError::Invalid);
                }
                (hdr.width[1], hdr.height, hdr.show_existing_frame)
            };
            *ctx.frame_hdr = frame_hdr_ref.as_frame_hdr_ptr();

            if let Some(tiles) = ctx.tile.as_mut() {
                tiles.clear();
            }
            *ctx.n_tiles = 0;

            if header.obu_type != DAV1D_OBU_FRAME
                && check_trailing_bits(gb, ctx.strict_std_compliance).is_err()
            {
                *ctx.frame_hdr = ptr::null_mut();
                return Err(ParseError::Invalid);
            }

            if ctx.frame_size_limit != 0
                && i64::from(width1) * i64::from(height) > i64::from(ctx.frame_size_limit)
            {
                log(
                    ctx.logger,
                    format_args!(
                        "Frame size {}x{} exceeds limit {}\n",
                        width1, height, ctx.frame_size_limit
                    ),
                );
                *ctx.frame_hdr = ptr::null_mut();
                return Err(ParseError::Immediate(-libc::ERANGE));
            }

            if header.obu_type == DAV1D_OBU_FRAME {
                if show_existing_frame != 0 {
                    *ctx.frame_hdr = ptr::null_mut();
                    return Err(ParseError::Invalid);
                }
                gb.bytealign();
                parse_tile_group(ctx, gb, in_data)?;
            }
        }
        DAV1D_OBU_TILE_GRP => {
            parse_tile_group(ctx, gb, in_data)?;
        }
        DAV1D_OBU_METADATA => {
            parse_metadata(ctx, gb)?;
        }
        DAV1D_OBU_TD => {
            *ctx.frame_flags |= PICTURE_FLAG_NEW_TEMPORAL_UNIT;
        }
        DAV1D_OBU_PADDING => {}
        _ => {
            log(
                ctx.logger,
                format_args!(
                    "Unknown OBU type {} of size {}\n",
                    header.obu_type,
                    gb.remaining().len() as isize,
                ),
            );
        }
    }

    if ctx.seq_hdr_ref.is_some() && !ctx.frame_hdr.is_null() {
        let frame_hdr = *ctx
            .frame_hdr_ref
            .as_ref()
            .expect("active frame_hdr must have frame_hdr_ref")
            .as_frame_hdr();

        if frame_hdr.show_existing_frame != 0 {
            let idx = usize::from(frame_hdr.existing_frame_idx);
            let ref_frame_type = ref_frame_hdr(ctx.refs, idx)
                .ok_or(ParseError::Invalid)?
                .frame_type;
            let should_skip = match ref_frame_type {
                DAV1D_FRAME_TYPE_INTER | DAV1D_FRAME_TYPE_SWITCH => {
                    ctx.decode_frame_type > DAV1D_DECODEFRAMETYPE_REFERENCE
                }
                DAV1D_FRAME_TYPE_INTRA => ctx.decode_frame_type > DAV1D_DECODEFRAMETYPE_INTRA,
                _ => false,
            };
            if should_skip {
                skip_frame(ctx);
                return Ok(ObuOutcome::Consumed(gb.len()));
            }
            if ctx.refs[idx].p.p.data[0].is_null() {
                return Err(ParseError::Invalid);
            }
            if ctx.strict_std_compliance && ctx.refs[idx].p.showable == 0 {
                return Err(ParseError::Invalid);
            }

            dav1d_thread_picture_ref(ctx.out, &ctx.refs[idx].p);
            let metadata = Metadata::from_stream_fields(
                *ctx.content_light,
                ctx.content_light_ref,
                *ctx.mastering_display,
                ctx.mastering_display_ref,
                ctx.itut_t35_ref,
            );
            dav1d_picture_copy_props(&mut ctx.out.p, metadata, in_data.timestamp);
            *ctx.itut_t35_ref = None;
            *ctx.event_flags |= dav1d_picture_get_event_flags(&ctx.refs[idx].p);

            if ref_frame_type == DAV1D_FRAME_TYPE_KEY {
                ctx.refs[idx].p.showable = 0;
                for i in 0..8 {
                    if i == idx {
                        continue;
                    }
                    if !ctx.refs[i].p.p.frame_hdr.is_null() {
                        dav1d_thread_picture_unref(&mut ctx.refs[i].p);
                    }
                    let src_p = ctx.refs[idx].p.clone();
                    dav1d_thread_picture_ref(&mut ctx.refs[i].p, &src_p);
                    let src_cdf = ctx.cdf[idx].clone();
                    dav1d_cdf_thread_unref(&mut ctx.cdf[i]);
                    dav1d_cdf_thread_ref(&mut ctx.cdf[i], &src_cdf);
                    ctx.refs[i].segmap = ctx.refs[idx].segmap.clone();
                    ctx.refs[i].refmvs = None;
                }
            }
            *ctx.frame_hdr = ptr::null_mut();
        } else if *ctx.n_tiles
            == i32::from(frame_hdr.tiling.cols) * i32::from(frame_hdr.tiling.rows)
        {
            let should_skip = match frame_hdr.frame_type {
                DAV1D_FRAME_TYPE_INTER | DAV1D_FRAME_TYPE_SWITCH => {
                    ctx.decode_frame_type > DAV1D_DECODEFRAMETYPE_REFERENCE
                        || (ctx.decode_frame_type == DAV1D_DECODEFRAMETYPE_REFERENCE
                            && frame_hdr.refresh_frame_flags == 0)
                }
                DAV1D_FRAME_TYPE_INTRA => {
                    ctx.decode_frame_type > DAV1D_DECODEFRAMETYPE_INTRA
                        || (ctx.decode_frame_type == DAV1D_DECODEFRAMETYPE_REFERENCE
                            && frame_hdr.refresh_frame_flags == 0)
                }
                _ => false,
            };
            if should_skip {
                skip_frame(ctx);
                return Ok(ObuOutcome::Consumed(gb.len()));
            }
            if ctx.tile.as_ref().is_none_or(Vec::is_empty) {
                return Err(ParseError::Invalid);
            }
            return Ok(ObuOutcome::SubmitFrame(gb.len()));
        }
    }

    Ok(ObuOutcome::Consumed(gb.len()))
}

/// Parses one OBU from `in_bytes` (backing `in_data`) and updates stream parser state in `ctx`.
pub(crate) fn dav1d_parse_obus(
    mut ctx: ObuContext<'_>,
    in_data: &Dav1dData,
    in_bytes: &[u8],
) -> Result<ObuOutcome, i32> {
    let mut gb = GetBits::new(in_bytes);
    match parse_obus_inner(&mut ctx, &mut gb, in_data) {
        Ok(outcome) => Ok(outcome),
        Err(ParseError::Immediate(err)) => Err(err),
        Err(ParseError::Invalid) => {
            *ctx.cached_error_timestamp = in_data.timestamp;
            log(
                ctx.logger,
                match gb.has_error() {
                    false => format_args!("Error parsing OBU data\n"),
                    true => format_args!("Overrun in OBU bit buffer\n"),
                },
            );
            Err(-libc::EINVAL)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decoder::{self, Error};

    struct BitWriter {
        bytes: Vec<u8>,
        cur: u8,
        bits: u8,
    }

    impl BitWriter {
        fn new() -> Self {
            Self {
                bytes: Vec::new(),
                cur: 0,
                bits: 0,
            }
        }

        fn put_bit(&mut self, bit: u32) {
            self.cur = (self.cur << 1) | ((bit & 1) as u8);
            self.bits += 1;
            if self.bits == 8 {
                self.bytes.push(self.cur);
                self.cur = 0;
                self.bits = 0;
            }
        }

        fn put_bits(&mut self, val: u32, n: u32) {
            for shift in (0..n).rev() {
                self.put_bit((val >> shift) & 1);
            }
        }

        fn put_trailing_bits(&mut self) {
            self.put_bit(1);
            while self.bits != 0 {
                self.put_bit(0);
            }
        }

        fn finish(mut self) -> Vec<u8> {
            if self.bits != 0 {
                self.cur <<= 8 - self.bits;
                self.bytes.push(self.cur);
            }
            self.bytes
        }
    }

    fn push_uleb128(out: &mut Vec<u8>, mut val: usize) {
        loop {
            let mut byte = (val & 0x7f) as u8;
            val >>= 7;
            if val != 0 {
                byte |= 0x80;
            }
            out.push(byte);
            if val == 0 {
                break;
            }
        }
    }

    fn wrap_obu(obu_type: Dav1dObuType, payload: &[u8]) -> Vec<u8> {
        wrap_obu_ext(obu_type, false, None, true, payload)
    }

    fn wrap_obu_ext(
        obu_type: Dav1dObuType,
        forbidden: bool,
        ext: Option<(u8, u8)>,
        has_size: bool,
        payload: &[u8],
    ) -> Vec<u8> {
        let mut out = Vec::new();
        let header = ((forbidden as u8) << 7)
            | (((obu_type as u8) & 0x0f) << 3)
            | ((ext.is_some() as u8) << 2)
            | ((has_size as u8) << 1);
        out.push(header);
        if let Some((tid, sid)) = ext {
            out.push(((tid & 0x07) << 5) | ((sid & 0x03) << 3));
        }
        if has_size {
            push_uleb128(&mut out, payload.len());
        }
        out.extend_from_slice(payload);
        out
    }

    #[derive(Clone, Copy)]
    struct SeqCfg {
        profile: u8,
        still_picture: bool,
        reduced_still: bool,
        width: u32,
        height: u32,
        hbd: u8,
        monochrome: bool,
        color_desc: Option<(u8, u8, u8)>,
        color_range: bool,
        ss_hor: bool,
        ss_ver: bool,
        chr: u8,
        separate_uv_delta_q: bool,
        film_grain: bool,
        decoder_buffer_delay: Option<u32>,
    }

    impl Default for SeqCfg {
        fn default() -> Self {
            Self {
                profile: 0,
                still_picture: true,
                reduced_still: true,
                width: 64,
                height: 48,
                hbd: 0,
                monochrome: false,
                color_desc: None,
                color_range: false,
                ss_hor: true,
                ss_ver: true,
                chr: 0,
                separate_uv_delta_q: false,
                film_grain: false,
                decoder_buffer_delay: None,
            }
        }
    }

    fn build_seq_hdr_payload(cfg: SeqCfg) -> Vec<u8> {
        let mut w = BitWriter::new();
        w.put_bits(u32::from(cfg.profile), 3);
        w.put_bit(u32::from(cfg.still_picture));
        w.put_bit(u32::from(cfg.reduced_still));
        if cfg.reduced_still {
            w.put_bits(4, 5); // seq_level_idx[0]
        } else {
            let has_timing = cfg.decoder_buffer_delay.is_some();
            w.put_bit(u32::from(has_timing));
            if has_timing {
                w.put_bits(1, 32); // num_units_in_tick
                w.put_bits(30, 32); // time_scale
                w.put_bit(1); // equal_picture_interval
                w.put_bit(1); // vlc 0 -> num_ticks_per_picture = 1
                w.put_bit(1); // decoder_model_info_present
                w.put_bits(7, 5); // buffer_delay_length = 8
                w.put_bits(1, 32); // num_units_in_decoding_tick
                w.put_bits(7, 5); // buffer_removal_delay_length = 8
                w.put_bits(7, 5); // frame_presentation_delay_length = 8
            }
            w.put_bit(0); // display_model_info_present
            w.put_bits(0, 5); // operating_points_cnt_minus_1 = 0 -> 1 op point
            w.put_bits(0, 12); // idc = 0
            w.put_bits(4, 5); // level = 2+1, minor=0 -> major=3 (no tier bit)
            if let Some(delay) = cfg.decoder_buffer_delay {
                w.put_bit(1); // decoder_model_param_present
                w.put_bits(delay, 8);
                w.put_bits(delay + 1, 8);
                w.put_bit(0); // low_delay_mode
            }
        }
        w.put_bits(15, 4); // width_n_bits = 16
        w.put_bits(15, 4); // height_n_bits = 16
        w.put_bits(cfg.width - 1, 16);
        w.put_bits(cfg.height - 1, 16);
        if !cfg.reduced_still {
            w.put_bit(0); // frame_id_numbers_present
        }
        w.put_bit(0); // sb128
        w.put_bit(1); // filter_intra
        w.put_bit(1); // intra_edge_filter
        if !cfg.reduced_still {
            w.put_bit(1); // inter_intra
            w.put_bit(1); // masked_compound
            w.put_bit(1); // warped_motion
            w.put_bit(1); // dual_filter
            w.put_bit(1); // order_hint
            w.put_bit(1); // jnt_comp
            w.put_bit(1); // ref_frame_mvs
            w.put_bit(1); // screen_content_tools = ADAPTIVE
            w.put_bit(1); // force_integer_mv = ADAPTIVE
            w.put_bits(7, 3); // order_hint_n_bits = 8
        }
        w.put_bit(0); // super_res
        w.put_bit(1); // cdef
        w.put_bit(1); // restoration

        // Color config
        w.put_bit(u32::from(cfg.hbd >= 1));
        if cfg.profile == 2 && cfg.hbd >= 1 {
            w.put_bit(u32::from(cfg.hbd == 2));
        }
        if cfg.profile != 1 {
            w.put_bit(u32::from(cfg.monochrome));
        }
        if let Some((pri, trc, mtrx)) = cfg.color_desc {
            w.put_bit(1);
            w.put_bits(u32::from(pri), 8);
            w.put_bits(u32::from(trc), 8);
            w.put_bits(u32::from(mtrx), 8);
        } else {
            w.put_bit(0);
        }
        let is_srgb = cfg.color_desc == Some((1, 13, 0));
        if cfg.monochrome {
            w.put_bit(u32::from(cfg.color_range));
        } else if !is_srgb {
            w.put_bit(u32::from(cfg.color_range));
            if cfg.profile == 2 && cfg.hbd == 2 {
                w.put_bit(u32::from(cfg.ss_hor));
                if cfg.ss_hor {
                    w.put_bit(u32::from(cfg.ss_ver));
                }
            }
            let (eff_hor, eff_ver) = match cfg.profile {
                0 => (true, true),
                1 => (false, false),
                2 => {
                    if cfg.hbd == 2 {
                        (cfg.ss_hor, cfg.ss_hor && cfg.ss_ver)
                    } else {
                        (true, false)
                    }
                }
                _ => (false, false),
            };
            if eff_hor && eff_ver {
                w.put_bits(u32::from(cfg.chr), 2);
            }
        }
        if !cfg.monochrome {
            w.put_bit(u32::from(cfg.separate_uv_delta_q));
        }
        w.put_bit(u32::from(cfg.film_grain));
        w.put_trailing_bits();
        w.finish()
    }

    struct TestObuHarness {
        strict: bool,
        operating_point: i32,
        frame_size_limit: u32,
        decode_frame_type: Dav1dDecodeFrameType,
        operating_point_idc: u32,
        max_spatial_id: i32,
        seq_hdr_pool: HeaderPool<Dav1dSequenceHeader>,
        seq_hdr_ref: Option<Dav1dRef>,
        seq_hdr: *mut Dav1dSequenceHeader,
        frame_hdr_pool: HeaderPool<Dav1dFrameHeader>,
        frame_hdr_ref: Option<Dav1dRef>,
        frame_hdr: *mut Dav1dFrameHeader,
        content_light_ref: Option<Dav1dRef>,
        content_light: *mut Dav1dContentLightLevel,
        mastering_display_ref: Option<Dav1dRef>,
        mastering_display: *mut Dav1dMasteringDisplay,
        itut_t35_ref: Option<Dav1dRef>,
        tile: Option<Vec<Dav1dTileGroup>>,
        n_tiles: i32,
        refs: [Dav1dContextRef; 8],
        cdf: [CdfThreadContext; 8],
        out: Dav1dThreadPicture,
        frame_flags: PictureFlags,
        event_flags: Dav1dEventFlags,
        cached_error_timestamp: i64,
    }

    impl TestObuHarness {
        fn new() -> Self {
            Self {
                strict: false,
                operating_point: 0,
                frame_size_limit: 0,
                decode_frame_type: DAV1D_DECODEFRAMETYPE_ALL,
                operating_point_idc: 0,
                max_spatial_id: 0,
                seq_hdr_pool: HeaderPool::new().unwrap(),
                seq_hdr_ref: None,
                seq_hdr: ptr::null_mut(),
                frame_hdr_pool: HeaderPool::new().unwrap(),
                frame_hdr_ref: None,
                frame_hdr: ptr::null_mut(),
                content_light_ref: None,
                content_light: ptr::null_mut(),
                mastering_display_ref: None,
                mastering_display: ptr::null_mut(),
                itut_t35_ref: None,
                tile: None,
                n_tiles: 0,
                refs: core::array::from_fn(|_| Dav1dContextRef {
                    p: Dav1dThreadPicture::EMPTY,
                    segmap: None,
                    refmvs: None,
                    refpoc: [0; 7],
                }),
                cdf: core::array::from_fn(|_| CdfThreadContext::EMPTY),
                out: Dav1dThreadPicture::EMPTY,
                frame_flags: 0,
                event_flags: 0,
                cached_error_timestamp: NO_TIMESTAMP,
            }
        }

        fn parse(&mut self, bytes: &[u8], timestamp: i64) -> Result<ObuOutcome, i32> {
            let in_data = Dav1dData::copy(bytes, timestamp).unwrap();
            let ctx = ObuContext {
                strict_std_compliance: self.strict,
                operating_point: self.operating_point,
                frame_size_limit: self.frame_size_limit,
                decode_frame_type: self.decode_frame_type,
                logger: None,
                operating_point_idc: &mut self.operating_point_idc,
                max_spatial_id: &mut self.max_spatial_id,
                seq_hdr_pool: Some(&self.seq_hdr_pool),
                seq_hdr_ref: &mut self.seq_hdr_ref,
                seq_hdr: &mut self.seq_hdr,
                frame_hdr_pool: Some(&self.frame_hdr_pool),
                frame_hdr_ref: &mut self.frame_hdr_ref,
                frame_hdr: &mut self.frame_hdr,
                content_light_ref: &mut self.content_light_ref,
                content_light: &mut self.content_light,
                mastering_display_ref: &mut self.mastering_display_ref,
                mastering_display: &mut self.mastering_display,
                itut_t35_ref: &mut self.itut_t35_ref,
                tile: &mut self.tile,
                n_tiles: &mut self.n_tiles,
                refs: &mut self.refs,
                cdf: &mut self.cdf,
                out: &mut self.out,
                frame_flags: &mut self.frame_flags,
                event_flags: &mut self.event_flags,
                cached_error_timestamp: &mut self.cached_error_timestamp,
            };
            dav1d_parse_obus(ctx, &in_data, bytes)
        }
    }

    impl Drop for TestObuHarness {
        fn drop(&mut self) {
            self.seq_hdr_ref = None;
            self.frame_hdr_ref = None;
            self.seq_hdr_pool.end();
            self.frame_hdr_pool.end();
        }
    }

    fn build_simple_reduced_keyframe_hdr(
        cols_bits: u32,
        max_log2_cols: u32,
        rows_bits: u32,
        max_log2_rows: u32,
    ) -> Vec<u8> {
        let mut w = BitWriter::new();
        // reduced_still_picture_header == 1:
        // disable_cdf_update, allow_screen_content_tools, force_integer_mv (skipped since KEY),
        // super_res (0 in seq), have_render_size=0, uniform_tile_spacing=1
        w.put_bit(0); // disable_cdf_update
        w.put_bit(0); // allow_screen_content_tools
        w.put_bit(0); // have_render_size
        w.put_bit(1); // uniform tile spacing
        for _ in 0..cols_bits {
            w.put_bit(1); // increment log2_cols
        }
        if cols_bits < max_log2_cols {
            w.put_bit(0); // stop log2_cols
        }
        for _ in 0..rows_bits {
            w.put_bit(1); // increment log2_rows
        }
        if rows_bits < max_log2_rows {
            w.put_bit(0); // stop log2_rows
        }
        if cols_bits + rows_bits > 0 {
            w.put_bits(0, cols_bits + rows_bits); // context_update_tile_id
            w.put_bits(0, 2); // tile_size_bytes_minus_1 = 0 -> 1 byte
        }
        w.put_bits(10, 8); // quant.yac = 10
        w.put_bit(0); // ydc_delta
        w.put_bit(0); // udc_delta
        w.put_bit(0); // uac_delta
        w.put_bit(0); // qm
        w.put_bit(0); // segmentation.enabled
        w.put_bit(0); // delta_q.present
        w.put_bits(0, 6); // loopfilter.level_y[0]
        w.put_bits(0, 6); // loopfilter.level_y[1]
        w.put_bits(0, 3); // sharpness
        w.put_bit(0); // mode_ref_delta_enabled
        w.put_bits(0, 2); // cdef damping
        w.put_bits(0, 2); // cdef n_bits
        w.put_bits(0, 6); // y_strength[0]
        w.put_bits(0, 6); // uv_strength[0]
        w.put_bits(0, 2); // restoration.type[0]
        w.put_bits(0, 2); // restoration.type[1]
        w.put_bits(0, 2); // restoration.type[2]
        w.put_bit(0); // txfm_mode = LARGEST
        w.put_bit(0); // reduced_txtp_set
        w.put_trailing_bits();
        w.finish()
    }

    #[test]
    fn sequence_headers_8_10_12bit_monochrome_still_and_color_config() {
        // 8-bit profile 0 I420 reduced still with explicit color config + film grain.
        let p0_8 = build_seq_hdr_payload(SeqCfg {
            profile: 0,
            still_picture: true,
            reduced_still: true,
            width: 320,
            height: 240,
            hbd: 0,
            monochrome: false,
            color_desc: Some((1, 1, 1)),
            color_range: true,
            chr: 1,
            separate_uv_delta_q: true,
            film_grain: true,
            ..SeqCfg::default()
        });
        let mut hdr = Dav1dSequenceHeader::default();
        assert_eq!(
            parse_seq_hdr(&mut hdr, &mut GetBits::new(&p0_8), true),
            Ok(())
        );
        assert_eq!(hdr.profile, 0);
        assert_eq!(hdr.still_picture, 1);
        assert_eq!(hdr.reduced_still_picture_header, 1);
        assert_eq!(hdr.max_width, 320);
        assert_eq!(hdr.max_height, 240);
        assert_eq!(hdr.hbd, 0);
        assert_eq!(hdr.layout, DAV1D_PIXEL_LAYOUT_I420);
        assert_eq!(hdr.pri, DAV1D_COLOR_PRI_BT709);
        assert_eq!(hdr.color_range, 1);
        assert_eq!(hdr.chr, 1);
        assert_eq!(hdr.separate_uv_delta_q, 1);
        assert_eq!(hdr.film_grain_present, 1);

        // 10-bit monochrome profile 0.
        let p0_10_mono = build_seq_hdr_payload(SeqCfg {
            profile: 0,
            still_picture: false,
            reduced_still: false,
            width: 128,
            height: 96,
            hbd: 1,
            monochrome: true,
            color_range: false,
            ..SeqCfg::default()
        });
        assert_eq!(
            parse_seq_hdr(&mut hdr, &mut GetBits::new(&p0_10_mono), true),
            Ok(())
        );
        assert_eq!(hdr.hbd, 1);
        assert_eq!(hdr.monochrome, 1);
        assert_eq!(hdr.layout, DAV1D_PIXEL_LAYOUT_I400);
        assert_eq!(hdr.ss_hor, 1);
        assert_eq!(hdr.ss_ver, 1);
        assert_eq!(hdr.chr, DAV1D_CHR_UNKNOWN);

        // 12-bit profile 2 I422 with timing + decoder model.
        let p2_12_422 = build_seq_hdr_payload(SeqCfg {
            profile: 2,
            still_picture: false,
            reduced_still: false,
            width: 640,
            height: 360,
            hbd: 2,
            monochrome: false,
            ss_hor: true,
            ss_ver: false,
            decoder_buffer_delay: Some(42),
            ..SeqCfg::default()
        });
        assert_eq!(
            parse_seq_hdr(&mut hdr, &mut GetBits::new(&p2_12_422), true),
            Ok(())
        );
        assert_eq!(hdr.profile, 2);
        assert_eq!(hdr.hbd, 2);
        assert_eq!(hdr.layout, DAV1D_PIXEL_LAYOUT_I422);
        assert_eq!(hdr.timing_info_present, 1);
        assert_eq!(hdr.decoder_model_info_present, 1);
        assert_eq!(hdr.operating_parameter_info[0].decoder_buffer_delay, 42);
        assert_eq!(hdr.operating_parameter_info[0].encoder_buffer_delay, 43);

        // Profile 1 sRGB identity implies I444 + full range.
        let p1_srgb = build_seq_hdr_payload(SeqCfg {
            profile: 1,
            color_desc: Some((1, 13, 0)),
            ..SeqCfg::default()
        });
        assert_eq!(
            parse_seq_hdr(&mut hdr, &mut GetBits::new(&p1_srgb), true),
            Ok(())
        );
        assert_eq!(hdr.layout, DAV1D_PIXEL_LAYOUT_I444);
        assert_eq!(hdr.color_range, 1);

        // Profile 0 with sRGB identity is invalid per spec.
        let p0_srgb = build_seq_hdr_payload(SeqCfg {
            profile: 0,
            color_desc: Some((1, 13, 0)),
            ..SeqCfg::default()
        });
        assert_eq!(
            parse_seq_hdr(&mut hdr, &mut GetBits::new(&p0_srgb), false),
            Err(-libc::EINVAL)
        );

        // Profile 0 with non-sRGB IDENTITY matrix: allowed non-strict, rejected strict.
        let p0_identity = build_seq_hdr_payload(SeqCfg {
            profile: 0,
            color_desc: Some((1, 1, 0)),
            ..SeqCfg::default()
        });
        assert_eq!(
            parse_seq_hdr(&mut hdr, &mut GetBits::new(&p0_identity), false),
            Ok(())
        );
        assert_eq!(
            parse_seq_hdr(&mut hdr, &mut GetBits::new(&p0_identity), true),
            Err(-libc::EINVAL)
        );

        // reduced_still_picture_header without still_picture is invalid.
        let bad_still = build_seq_hdr_payload(SeqCfg {
            still_picture: false,
            reduced_still: true,
            ..SeqCfg::default()
        });
        assert_eq!(
            parse_seq_hdr(&mut hdr, &mut GetBits::new(&bad_still), false),
            Err(-libc::EINVAL)
        );

        // Profile > 2 is invalid.
        let bad_profile = [0b011_00000u8, 0x80];
        assert_eq!(
            parse_seq_hdr(&mut hdr, &mut GetBits::new(&bad_profile), false),
            Err(-libc::EINVAL)
        );
    }

    #[test]
    fn parse_sequence_header_takes_last_header_and_maps_errors() {
        assert_eq!(decoder::parse_sequence_header(&[]), Err(Error::Invalid));

        let td_only = wrap_obu(DAV1D_OBU_TD, &[]);
        assert_eq!(
            decoder::parse_sequence_header(&td_only),
            Err(Error::NotFound)
        );

        let first = build_seq_hdr_payload(SeqCfg {
            width: 100,
            height: 80,
            ..SeqCfg::default()
        });
        let second = build_seq_hdr_payload(SeqCfg {
            width: 256,
            height: 144,
            hbd: 1,
            ..SeqCfg::default()
        });
        let mut stream = Vec::new();
        stream.extend_from_slice(&wrap_obu(DAV1D_OBU_TD, &[]));
        stream.extend_from_slice(&wrap_obu_ext(
            DAV1D_OBU_SEQ_HDR,
            false,
            Some((0, 0)),
            true,
            &first,
        ));
        stream.extend_from_slice(&wrap_obu(DAV1D_OBU_PADDING, &[0, 0, 0]));
        // Last sequence header without length field (consumes rest of stream).
        stream.extend_from_slice(&wrap_obu_ext(
            DAV1D_OBU_SEQ_HDR,
            false,
            None,
            false,
            &second,
        ));

        let parsed = decoder::parse_sequence_header(&stream).unwrap();
        assert_eq!(parsed.max_width, 256);
        assert_eq!(parsed.max_height, 144);
        assert_eq!(parsed.hbd, 1);

        // Truncated OBU length field reports Invalid.
        let truncated = [0x0a, 0x20, 0x00]; // SEQ_HDR claiming 32 bytes with only 1 byte
        assert_eq!(
            decoder::parse_sequence_header(&truncated),
            Err(Error::Invalid)
        );
    }

    #[test]
    fn trailing_bits_check_strict_and_non_strict() {
        // Valid trailing one bit + zero padding + zero trailing byte.
        let valid = [0b1000_0000u8, 0x00];
        assert_eq!(
            check_trailing_bits(&mut GetBits::new(&valid), false),
            Ok(())
        );
        assert_eq!(check_trailing_bits(&mut GetBits::new(&valid), true), Ok(()));

        // Zero instead of trailing one bit.
        let no_one = [0x00u8];
        assert_eq!(
            check_trailing_bits(&mut GetBits::new(&no_one), false),
            Ok(())
        );
        assert_eq!(
            check_trailing_bits(&mut GetBits::new(&no_one), true),
            Err(-libc::EINVAL)
        );

        // Non-zero bit in same byte after trailing one bit.
        let nonzero_in_byte = [0b1000_0001u8];
        assert_eq!(
            check_trailing_bits(&mut GetBits::new(&nonzero_in_byte), false),
            Ok(())
        );
        assert_eq!(
            check_trailing_bits(&mut GetBits::new(&nonzero_in_byte), true),
            Err(-libc::EINVAL)
        );

        // Non-zero trailing byte after valid trailing one bit.
        let nonzero_tail = [0b1000_0000u8, 0x01];
        assert_eq!(
            check_trailing_bits(&mut GetBits::new(&nonzero_tail), false),
            Ok(())
        );
        assert_eq!(
            check_trailing_bits(&mut GetBits::new(&nonzero_tail), true),
            Err(-libc::EINVAL)
        );

        // Overrun: read all 8 bits first, then check_trailing_bits hits EOF.
        let mut gb = GetBits::new(&[0xff]);
        let _ = gb.get_bits(8);
        assert_eq!(check_trailing_bits(&mut gb, false), Err(-libc::EINVAL));
    }

    #[test]
    fn parse_obus_metadata_cll_mdcv_and_itut_t35() {
        let mut h = TestObuHarness::new();
        h.strict = true;

        // HDR CLL: max_cll = 1000, max_fall = 400 + trailing 0x80.
        let mut cll_payload = Vec::new();
        push_uleb128(&mut cll_payload, OBU_META_HDR_CLL as usize);
        cll_payload.extend_from_slice(&1000u16.to_be_bytes());
        cll_payload.extend_from_slice(&400u16.to_be_bytes());
        cll_payload.push(0x80);
        let cll_obu = wrap_obu(DAV1D_OBU_METADATA, &cll_payload);
        assert_eq!(
            h.parse(&cll_obu, 10),
            Ok(ObuOutcome::Consumed(cll_obu.len()))
        );
        assert!(h.content_light_ref.is_some());
        assert!(!h.content_light.is_null());

        // Malformed CLL trailing bits in strict mode -> -EINVAL.
        let mut bad_cll = cll_payload.clone();
        *bad_cll.last_mut().unwrap() = 0x00;
        let bad_cll_obu = wrap_obu(DAV1D_OBU_METADATA, &bad_cll);
        assert_eq!(h.parse(&bad_cll_obu, 11), Err(-libc::EINVAL));
        assert_eq!(h.cached_error_timestamp, 11);

        // HDR MDCV.
        let mut mdcv_payload = Vec::new();
        push_uleb128(&mut mdcv_payload, OBU_META_HDR_MDCV as usize);
        for v in [35400u16, 14600, 8500, 39850, 6550, 2300, 15635, 16450] {
            mdcv_payload.extend_from_slice(&v.to_be_bytes());
        }
        mdcv_payload.extend_from_slice(&10_000_000u32.to_be_bytes());
        mdcv_payload.extend_from_slice(&50u32.to_be_bytes());
        mdcv_payload.push(0x80);
        let mdcv_obu = wrap_obu(DAV1D_OBU_METADATA, &mdcv_payload);
        assert_eq!(
            h.parse(&mdcv_obu, 12),
            Ok(ObuOutcome::Consumed(mdcv_obu.len()))
        );
        assert!(h.mastering_display_ref.is_some());
        assert!(!h.mastering_display.is_null());

        // ITU-T T.35: standard country code 0xb5 + payload + 0x80 + 0x00 padding.
        let mut t35_1 = Vec::new();
        push_uleb128(&mut t35_1, OBU_META_ITUT_T35 as usize);
        t35_1.extend_from_slice(&[0xb5, 0x00, 0x3c, 0x80, 0x00]);
        let t35_1_obu = wrap_obu(DAV1D_OBU_METADATA, &t35_1);
        assert_eq!(
            h.parse(&t35_1_obu, 13),
            Ok(ObuOutcome::Consumed(t35_1_obu.len()))
        );

        // ITU-T T.35: extended country code 0xff, 0x42 + payload + 0x80.
        let mut t35_2 = Vec::new();
        push_uleb128(&mut t35_2, OBU_META_ITUT_T35 as usize);
        t35_2.extend_from_slice(&[0xff, 0x42, 0xde, 0xad, 0xbe, 0xef, 0x80]);
        let t35_2_obu = wrap_obu(DAV1D_OBU_METADATA, &t35_2);
        assert_eq!(
            h.parse(&t35_2_obu, 14),
            Ok(ObuOutcome::Consumed(t35_2_obu.len()))
        );

        // Malformed ITU-T T.35 (missing 0x80 terminator): logged and ignored without error.
        let mut t35_bad = Vec::new();
        push_uleb128(&mut t35_bad, OBU_META_ITUT_T35 as usize);
        t35_bad.extend_from_slice(&[0xb5, 0x01, 0x02]);
        let t35_bad_obu = wrap_obu(DAV1D_OBU_METADATA, &t35_bad);
        assert_eq!(
            h.parse(&t35_bad_obu, 15),
            Ok(ObuOutcome::Consumed(t35_bad_obu.len()))
        );

        let items = h.itut_t35_ref.as_ref().unwrap().itut_t35_items();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].country_code, 0xb5);
        assert_eq!(items[0].country_code_extension, 0);
        assert_eq!(items[0].payload, &[0x00, 0x3c]);
        assert_eq!(items[1].country_code, 0xff);
        assert_eq!(items[1].country_code_extension, 0x42);
        assert_eq!(items[1].payload, &[0xde, 0xad, 0xbe, 0xef]);

        // Scalability, timecode, and unknown (> 31) metadata OBUs are ignored cleanly.
        for meta_type in [OBU_META_SCALABILITY, OBU_META_TIMECODE, 40] {
            let mut p = Vec::new();
            push_uleb128(&mut p, meta_type as usize);
            p.push(0x80);
            let obu = wrap_obu(DAV1D_OBU_METADATA, &p);
            assert_eq!(h.parse(&obu, 16), Ok(ObuOutcome::Consumed(obu.len())));
        }
    }

    #[test]
    fn parse_obus_malformed_sequence_changes_limits_and_tile_groups() {
        let mut h = TestObuHarness::new();

        // Forbidden bit: ignored in non-strict mode, rejected in strict mode.
        let forbidden_td = wrap_obu_ext(DAV1D_OBU_TD, true, None, true, &[]);
        assert_eq!(
            h.parse(&forbidden_td, 1),
            Ok(ObuOutcome::Consumed(forbidden_td.len()))
        );
        h.strict = true;
        assert_eq!(h.parse(&forbidden_td, 2), Err(-libc::EINVAL));
        assert_eq!(h.cached_error_timestamp, 2);
        h.strict = false;

        // Frame header before sequence header -> -EINVAL.
        let fh = build_simple_reduced_keyframe_hdr(0, 0, 0, 0);
        let fh_obu = wrap_obu(DAV1D_OBU_FRAME_HDR, &fh);
        assert_eq!(h.parse(&fh_obu, 3), Err(-libc::EINVAL));

        // Tile group before frame header -> -EINVAL.
        let tg_obu = wrap_obu(DAV1D_OBU_TILE_GRP, &[0x00]);
        assert_eq!(h.parse(&tg_obu, 4), Err(-libc::EINVAL));

        // Sequence header change vs operating_parameter_info-only change.
        let seq_v1 = wrap_obu(
            DAV1D_OBU_SEQ_HDR,
            &build_seq_hdr_payload(SeqCfg {
                still_picture: false,
                reduced_still: false,
                width: 128,
                height: 128,
                decoder_buffer_delay: Some(10),
                ..SeqCfg::default()
            }),
        );
        assert_eq!(h.parse(&seq_v1, 5), Ok(ObuOutcome::Consumed(seq_v1.len())));
        assert_ne!(h.frame_flags & PICTURE_FLAG_NEW_SEQUENCE, 0);
        h.frame_flags = 0;

        let seq_op_only = wrap_obu(
            DAV1D_OBU_SEQ_HDR,
            &build_seq_hdr_payload(SeqCfg {
                still_picture: false,
                reduced_still: false,
                width: 128,
                height: 128,
                decoder_buffer_delay: Some(20),
                ..SeqCfg::default()
            }),
        );
        assert_eq!(
            h.parse(&seq_op_only, 6),
            Ok(ObuOutcome::Consumed(seq_op_only.len()))
        );
        assert_eq!(h.frame_flags & PICTURE_FLAG_NEW_SEQUENCE, 0);
        assert_ne!(h.frame_flags & PICTURE_FLAG_NEW_OP_PARAMS_INFO, 0);
        h.frame_flags = 0;

        // New sequence header with reduced still 128x128 triggers NEW_SEQUENCE.
        let seq_reduced = wrap_obu(
            DAV1D_OBU_SEQ_HDR,
            &build_seq_hdr_payload(SeqCfg {
                width: 128,
                height: 128,
                ..SeqCfg::default()
            }),
        );
        assert_eq!(
            h.parse(&seq_reduced, 7),
            Ok(ObuOutcome::Consumed(seq_reduced.len()))
        );
        assert_ne!(h.frame_flags & PICTURE_FLAG_NEW_SEQUENCE, 0);

        // Frame size limit returns -ERANGE without updating cached_error_timestamp.
        h.frame_size_limit = 64 * 64;
        h.cached_error_timestamp = NO_TIMESTAMP;
        let fh_2x2 = wrap_obu(
            DAV1D_OBU_FRAME_HDR,
            &build_simple_reduced_keyframe_hdr(1, 1, 1, 1),
        );
        assert_eq!(h.parse(&fh_2x2, 8), Err(-libc::ERANGE));
        assert_eq!(h.cached_error_timestamp, NO_TIMESTAMP);
        h.frame_size_limit = 0;

        // Parse 2x2 tiles (4 tiles total, 2 bits for start/end).
        assert_eq!(h.parse(&fh_2x2, 9), Ok(ObuOutcome::Consumed(fh_2x2.len())));
        assert!(!h.frame_hdr.is_null());

        // Out-of-order tile group (have_tile_pos=1, start=1, end=1 when n_tiles=0) -> -EINVAL.
        let mut bad_tg = BitWriter::new();
        bad_tg.put_bit(1); // have_tile_pos
        bad_tg.put_bits(1, 2); // start = 1 (expected 0)
        bad_tg.put_bits(1, 2); // end = 1
        let bad_tg_obu = wrap_obu(DAV1D_OBU_TILE_GRP, &bad_tg.finish());
        assert_eq!(h.parse(&bad_tg_obu, 10), Err(-libc::EINVAL));
        assert_eq!(h.n_tiles, 0);

        // Valid sequential tile groups: tiles 0..=1 then tiles 2..=3 -> SubmitFrame!
        let mut tg0 = BitWriter::new();
        tg0.put_bit(1);
        tg0.put_bits(0, 2); // start = 0
        tg0.put_bits(1, 2); // end = 1
        let mut tg0_bytes = tg0.finish();
        tg0_bytes.push(0xaa);
        let tg0_obu = wrap_obu(DAV1D_OBU_TILE_GRP, &tg0_bytes);
        assert_eq!(
            h.parse(&tg0_obu, 11),
            Ok(ObuOutcome::Consumed(tg0_obu.len()))
        );
        assert_eq!(h.n_tiles, 2);

        let mut tg1 = BitWriter::new();
        tg1.put_bit(1);
        tg1.put_bits(2, 2); // start = 2
        tg1.put_bits(3, 2); // end = 3
        let mut tg1_bytes = tg1.finish();
        tg1_bytes.push(0xbb);
        let tg1_obu = wrap_obu(DAV1D_OBU_TILE_GRP, &tg1_bytes);
        assert_eq!(
            h.parse(&tg1_obu, 12),
            Ok(ObuOutcome::SubmitFrame(tg1_obu.len()))
        );
        assert_eq!(h.n_tiles, 4);
        assert_eq!(h.tile.as_ref().unwrap().len(), 2);
    }
}
