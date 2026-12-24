/*
 * Copyright (c) 2020, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/av1_noise_estimate.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::av1::encoder::types::*;
use crate::types::*;

#[inline]
unsafe extern "C-unwind" fn is_frame_resize_pending(cpi: *const AV1_COMP) -> i32 {
    let resize_pending_params: *const ResizePendingParams = &(*cpi).resize_pending_params;
    return ((*resize_pending_params).width != 0
        && (*resize_pending_params).height != 0
        && ((*cpi).common.width != (*resize_pending_params).width
            || (*cpi).common.height != (*resize_pending_params).height)) as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_noise_estimate_init"
)]
pub unsafe extern "C-unwind" fn av1_noise_estimate_init(
    ne: *mut NOISE_ESTIMATE,
    width: i32,
    height: i32,
) {
    let area: i64 = width as i64 * height as i64;
    (*ne).enabled = 0;
    (*ne).level = (if area < (1280 * 720) as i64 {
        kLowLow as i32
    } else {
        kLow as i32
    }) as NOISE_LEVEL;
    (*ne).value = 0;
    (*ne).count = 0;
    (*ne).thresh = 90;
    (*ne).last_w = 0;
    (*ne).last_h = 0;
    if area >= (1920 * 1080) as i64 {
        (*ne).thresh = 200;
    } else if area >= (1280 * 720) as i64 {
        (*ne).thresh = 140;
    } else if area >= (640 * 360) as i64 {
        (*ne).thresh = 115;
    }
    (*ne).num_frames_estimate = 15;
    (*ne).adapt_thresh = 3 * (*ne).thresh >> 1;
}
unsafe extern "C-unwind" fn enable_noise_estimation(cpi: *mut AV1_COMP) -> i32 {
    let resize_pending: i32 = is_frame_resize_pending(cpi) as i32;
    if (*(*cpi).common.seq_params).use_highbitdepth != 0 {
        return 0;
    }
    if (*cpi).oxcf.pass as u32 == AOM_RC_ONE_PASS as i32 as u32
        && (*cpi).oxcf.rc_cfg.mode as u32 == AOM_CBR as i32 as u32
        && (*cpi).oxcf.q_cfg.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32
        && (*cpi).oxcf.speed >= 5
        && resize_pending == 0
        && (*(*cpi).ppi).use_svc == 0
        && (*cpi).oxcf.tune_cfg.content as u32 != AOM_CONTENT_SCREEN as i32 as u32
        && (*cpi).common.width * (*cpi).common.height >= 640 * 360
    {
        return 1;
    } else {
        return 0;
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_noise_estimate_extract_level"
)]
pub unsafe extern "C-unwind" fn av1_noise_estimate_extract_level(
    ne: *mut NOISE_ESTIMATE,
) -> NOISE_LEVEL {
    let mut noise_level: i32 = kLowLow as i32;
    if (*ne).value > (*ne).thresh << 1 {
        noise_level = kHigh as i32;
    } else if (*ne).value > (*ne).thresh {
        noise_level = kMedium as i32;
    } else if (*ne).value > (*ne).thresh >> 1 {
        noise_level = kLow as i32;
    } else {
        noise_level = kLowLow as i32;
    }
    return noise_level as NOISE_LEVEL;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_update_noise_estimate"
)]
pub unsafe extern "C-unwind" fn av1_update_noise_estimate(cpi: *mut AV1_COMP) {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let mi_params: *const CommonModeInfoParams = &(*cm).mi_params;
    let ne: *mut NOISE_ESTIMATE = &raw mut (*cpi).noise_estimate;
    let low_res: i32 = ((*cm).width <= 352 && (*cm).height <= 288) as i32;
    let frame_period: i32 = 8;
    let thresh_consec_zeromv: i32 = 2;
    let mut frame_counter: i32 = (*cm).current_frame.frame_number as i32;
    let last_source: *mut YV12_BUFFER_CONFIG = (*cpi).last_source;
    (*ne).enabled = enable_noise_estimation(cpi);
    if (*cpi).svc.number_spatial_layers > 1 {
        frame_counter = (*cpi).svc.current_superframe as i32;
    }
    if (*ne).enabled == 0
        || frame_counter % frame_period != 0
        || last_source.is_null()
        || (*cpi).svc.number_spatial_layers == 1
            && ((*ne).last_w != (*cm).width || (*ne).last_h != (*cm).height)
    {
        if !last_source.is_null() {
            (*ne).last_w = (*cm).width;
            (*ne).last_h = (*cm).height;
        }
        return;
    } else if frame_counter > 60
        && (*cpi).svc.num_encoded_top_layer > 1
        && (*cpi).rc.frames_since_key > (*cpi).svc.number_spatial_layers
        && (*cpi).svc.spatial_layer_id == (*cpi).svc.number_spatial_layers - 1
        && (*cpi).rc.avg_frame_low_motion < (if low_res != 0 { 60 } else { 40 })
    {
        (*ne).level = kLowLow;
        (*ne).count = 0;
        (*ne).num_frames_estimate = 10;
        return;
    } else {
        let bin_size: u32 = 100 as u32;
        let mut hist: [u32; 20] = [
            0 as u32, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ];
        let mut hist_avg: [u32; 20] = [0; 20];
        let mut max_bin: u32 = 0 as u32;
        let mut max_bin_count: u32 = 0 as u32;
        let mut bin_cnt: u32 = 0;
        let bsize: BLOCK_SIZE = BLOCK_16X16;
        let mut src_y: *const u8 = (*(*cpi).source).c2rust_unnamed_4.c2rust_unnamed.y_buffer;
        let src_ystride: i32 = (*(*cpi).source).c2rust_unnamed_3.c2rust_unnamed.y_stride;
        let mut last_src_y: *const u8 = (*last_source).c2rust_unnamed_4.c2rust_unnamed.y_buffer;
        let last_src_ystride: i32 = (*last_source).c2rust_unnamed_3.c2rust_unnamed.y_stride;
        let mut mi_row: i32 = 0;
        let mut mi_col: i32 = 0;
        let mut num_low_motion: i32 = 0;
        let mut frame_low_motion: i32 = 1;
        mi_row = 0;
        while mi_row < (*mi_params).mi_rows {
            mi_col = 0;
            while mi_col < (*mi_params).mi_cols {
                let bl_index: i32 = (mi_row >> 1) * ((*mi_params).mi_cols >> 1) + (mi_col >> 1);
                if *((*cpi).consec_zero_mv).offset(bl_index as isize) as i32 > thresh_consec_zeromv
                {
                    num_low_motion += 1;
                }
                mi_col += 2;
            }
            mi_row += 2;
        }
        if num_low_motion < 3 * ((*mi_params).mi_rows * (*mi_params).mi_cols) >> 2 >> 3 {
            frame_low_motion = 0;
        }
        mi_row = 0;
        while mi_row < (*mi_params).mi_rows {
            mi_col = 0;
            while mi_col < (*mi_params).mi_cols {
                if mi_row % 8 == 0
                    && mi_col % 8 == 0
                    && mi_row < (*mi_params).mi_rows - 3
                    && mi_col < (*mi_params).mi_cols - 3
                {
                    let bl_index_0: i32 =
                        (mi_row >> 1) * ((*mi_params).mi_cols >> 1) + (mi_col >> 1);
                    let bl_index1: i32 = bl_index_0 + 1;
                    let bl_index2: i32 = bl_index_0 + ((*mi_params).mi_cols >> 1);
                    let bl_index3: i32 = bl_index2 + 1;
                    let consec_zeromv: i32 = if (*((*cpi).consec_zero_mv)
                        .offset(bl_index_0 as isize)
                        as i32)
                        < (if (*((*cpi).consec_zero_mv).offset(bl_index1 as isize) as i32)
                            < (if (*((*cpi).consec_zero_mv).offset(bl_index2 as isize) as i32)
                                < *((*cpi).consec_zero_mv).offset(bl_index3 as isize) as i32
                            {
                                *((*cpi).consec_zero_mv).offset(bl_index2 as isize) as i32
                            } else {
                                *((*cpi).consec_zero_mv).offset(bl_index3 as isize) as i32
                            })
                        {
                            *((*cpi).consec_zero_mv).offset(bl_index1 as isize) as i32
                        } else {
                            if (*((*cpi).consec_zero_mv).offset(bl_index2 as isize) as i32)
                                < *((*cpi).consec_zero_mv).offset(bl_index3 as isize) as i32
                            {
                                *((*cpi).consec_zero_mv).offset(bl_index2 as isize) as i32
                            } else {
                                *((*cpi).consec_zero_mv).offset(bl_index3 as isize) as i32
                            }
                        }) {
                        *((*cpi).consec_zero_mv).offset(bl_index_0 as isize) as i32
                    } else if (*((*cpi).consec_zero_mv).offset(bl_index1 as isize) as i32)
                        < (if (*((*cpi).consec_zero_mv).offset(bl_index2 as isize) as i32)
                            < *((*cpi).consec_zero_mv).offset(bl_index3 as isize) as i32
                        {
                            *((*cpi).consec_zero_mv).offset(bl_index2 as isize) as i32
                        } else {
                            *((*cpi).consec_zero_mv).offset(bl_index3 as isize) as i32
                        })
                    {
                        *((*cpi).consec_zero_mv).offset(bl_index1 as isize) as i32
                    } else if (*((*cpi).consec_zero_mv).offset(bl_index2 as isize) as i32)
                        < *((*cpi).consec_zero_mv).offset(bl_index3 as isize) as i32
                    {
                        *((*cpi).consec_zero_mv).offset(bl_index2 as isize) as i32
                    } else {
                        *((*cpi).consec_zero_mv).offset(bl_index3 as isize) as i32
                    };
                    if frame_low_motion != 0
                        && consec_zeromv > thresh_consec_zeromv
                        && (*cpi).rc.high_source_sad == 0
                    {
                        let mut sse: u32 = 0;
                        let variance: u32 = ((*(*cpi).ppi).fn_ptr[bsize as usize].vf)
                            .expect("non-null function pointer")(
                            src_y,
                            src_ystride,
                            last_src_y,
                            last_src_ystride,
                            &raw mut sse,
                        );
                        let hist_index: u32 = variance.wrapping_div(bin_size);
                        if hist_index < MAX_VAR_HIST_BINS as u32 {
                            hist[hist_index as usize] = (hist[hist_index as usize]).wrapping_add(1);
                        } else if hist_index < (3 * (MAX_VAR_HIST_BINS >> 1)) as u32 {
                            hist[(MAX_VAR_HIST_BINS - 1) as usize] =
                                (hist[(MAX_VAR_HIST_BINS - 1) as usize]).wrapping_add(1);
                        }
                    }
                }
                src_y = src_y.offset(4);
                last_src_y = last_src_y.offset(4);
                mi_col += 1;
            }
            src_y = src_y.offset(((src_ystride << 2) - ((*mi_params).mi_cols << 2)) as isize);
            last_src_y =
                last_src_y.offset(((last_src_ystride << 2) - ((*mi_params).mi_cols << 2)) as isize);
            mi_row += 1;
        }
        (*ne).last_w = (*cm).width;
        (*ne).last_h = (*cm).height;
        if hist[0] > 10 as u32 && hist[(MAX_VAR_HIST_BINS - 1) as usize] > hist[0] >> 2 {
            hist[0] = 0 as u32;
            hist[1] >>= 2;
            hist[2] >>= 2;
            hist[3] >>= 2;
            hist[4] >>= 1;
            hist[5] >>= 1;
            hist[6] = (3 as u32).wrapping_mul(hist[6]) >> 1;
            hist[(MAX_VAR_HIST_BINS - 1) as usize] >>= 1;
        }
        bin_cnt = 0 as u32;
        while bin_cnt < MAX_VAR_HIST_BINS as u32 {
            if bin_cnt == 0 as u32 {
                hist_avg[bin_cnt as usize] = (hist[0])
                    .wrapping_add(hist[1])
                    .wrapping_add(hist[2])
                    .wrapping_div(3 as u32);
            } else if bin_cnt == (MAX_VAR_HIST_BINS - 1) as u32 {
                hist_avg[bin_cnt as usize] = hist[(MAX_VAR_HIST_BINS - 1) as usize] >> 2;
            } else if bin_cnt == (MAX_VAR_HIST_BINS - 2) as u32 {
                hist_avg[bin_cnt as usize] = (hist[bin_cnt.wrapping_sub(1 as u32) as usize])
                    .wrapping_add((2 as u32).wrapping_mul(hist[bin_cnt as usize]))
                    .wrapping_add(hist[bin_cnt.wrapping_add(1 as u32) as usize] >> 1)
                    .wrapping_add(2 as u32)
                    >> 2;
            } else {
                hist_avg[bin_cnt as usize] = (hist[bin_cnt.wrapping_sub(1 as u32) as usize])
                    .wrapping_add((2 as u32).wrapping_mul(hist[bin_cnt as usize]))
                    .wrapping_add(hist[bin_cnt.wrapping_add(1 as u32) as usize])
                    .wrapping_add(2 as u32)
                    >> 2;
            }
            if hist_avg[bin_cnt as usize] > max_bin_count {
                max_bin_count = hist_avg[bin_cnt as usize];
                max_bin = bin_cnt;
            }
            bin_cnt = bin_cnt.wrapping_add(1);
        }
        (*ne).value =
            (((3 * (*ne).value) as u32).wrapping_add(max_bin.wrapping_mul(40 as u32)) >> 2) as i32;
        if ((*ne).level as u32) < kMedium as i32 as u32 && (*ne).value > (*ne).adapt_thresh {
            (*ne).count = (*ne).num_frames_estimate;
        } else {
            (*ne).count += 1;
        }
        if (*ne).count == (*ne).num_frames_estimate {
            (*ne).num_frames_estimate = 30;
            (*ne).count = 0;
            (*ne).level = av1_noise_estimate_extract_level(ne);
        }
    };
}
