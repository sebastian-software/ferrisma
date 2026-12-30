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

use crate::av1::encoder::encoder::is_frame_resize_pending;
use crate::av1::encoder::types::*;
use crate::types::*;

#[forbid(unsafe_code)]
mod core {
    use crate::av1::encoder::types::*;
    use crate::types::*;

    pub(super) const FRAME_PERIOD: i32 = 8;
    pub(super) const THRESH_CONSEC_ZEROMV: i32 = 2;
    const BIN_SIZE: u32 = 100;

    #[inline]
    pub(super) fn noise_estimate_init(width: i32, height: i32) -> NOISE_ESTIMATE {
        let area = i64::from(width) * i64::from(height);
        let level = if area < 1280 * 720 { kLowLow } else { kLow };
        let thresh = if area >= 1920 * 1080 {
            200
        } else if area >= 1280 * 720 {
            140
        } else if area >= 640 * 360 {
            115
        } else {
            90
        };
        NOISE_ESTIMATE {
            enabled: 0,
            level,
            value: 0,
            thresh,
            adapt_thresh: (3 * thresh) >> 1,
            count: 0,
            last_w: 0,
            last_h: 0,
            num_frames_estimate: 15,
        }
    }

    #[inline]
    pub(super) fn should_enable_noise_estimation(
        use_highbitdepth: i32,
        pass: aom_enc_pass,
        rc_mode: aom_rc_mode,
        aq_mode: AQ_MODE,
        speed: i32,
        resize_pending: bool,
        use_svc: i32,
        content: aom_tune_content,
        width: i32,
        height: i32,
    ) -> i32 {
        if use_highbitdepth != 0 {
            return 0;
        }
        i32::from(
            pass == AOM_RC_ONE_PASS
                && rc_mode == AOM_CBR
                && u32::from(aq_mode) == CYCLIC_REFRESH_AQ
                && speed >= 5
                && !resize_pending
                && use_svc == 0
                && content != AOM_CONTENT_SCREEN
                && width * height >= 640 * 360,
        )
    }

    #[inline]
    pub(super) fn noise_estimate_extract_level(value: i32, thresh: i32) -> NOISE_LEVEL {
        if value > (thresh << 1) {
            kHigh
        } else if value > thresh {
            kMedium
        } else if value > (thresh >> 1) {
            kLow
        } else {
            kLowLow
        }
    }

    #[inline]
    pub(super) fn is_frame_low_motion(consec_zero_mv: &[u8], mi_rows: i32, mi_cols: i32) -> bool {
        let half_cols = (mi_cols >> 1) as usize;
        let mut num_low_motion = 0i32;
        let mut mi_row = 0i32;
        while mi_row < mi_rows {
            let row_base = ((mi_row >> 1) as usize) * half_cols;
            let mut mi_col = 0i32;
            while mi_col < mi_cols {
                let bl_index = row_base + ((mi_col >> 1) as usize);
                if i32::from(consec_zero_mv[bl_index]) > THRESH_CONSEC_ZEROMV {
                    num_low_motion += 1;
                }
                mi_col += 2;
            }
            mi_row += 2;
        }
        num_low_motion >= ((3 * (mi_rows * mi_cols)) >> 2 >> 3)
    }

    #[inline]
    pub(super) fn min_consec_zeromv_16x16(
        consec_zero_mv: &[u8],
        mi_row: i32,
        mi_col: i32,
        half_cols: usize,
    ) -> i32 {
        let bl0 = ((mi_row >> 1) as usize) * half_cols + ((mi_col >> 1) as usize);
        let bl1 = bl0 + 1;
        let bl2 = bl0 + half_cols;
        let bl3 = bl2 + 1;
        let v0 = i32::from(consec_zero_mv[bl0]);
        let v1 = i32::from(consec_zero_mv[bl1]);
        let v2 = i32::from(consec_zero_mv[bl2]);
        let v3 = i32::from(consec_zero_mv[bl3]);
        v0.min(v1).min(v2.min(v3))
    }

    #[inline]
    pub(super) fn record_variance_bin(hist: &mut [u32; MAX_VAR_HIST_BINS as usize], variance: u32) {
        let hist_index = variance.wrapping_div(BIN_SIZE);
        if hist_index < MAX_VAR_HIST_BINS as u32 {
            hist[hist_index as usize] = hist[hist_index as usize].wrapping_add(1);
        } else if hist_index < (3 * (MAX_VAR_HIST_BINS >> 1)) as u32 {
            let last = (MAX_VAR_HIST_BINS - 1) as usize;
            hist[last] = hist[last].wrapping_add(1);
        }
    }

    #[inline]
    pub(super) fn finalize_noise_estimate(
        ne: &mut NOISE_ESTIMATE,
        hist: &mut [u32; MAX_VAR_HIST_BINS as usize],
        width: i32,
        height: i32,
    ) {
        const BINS: usize = MAX_VAR_HIST_BINS as usize;
        ne.last_w = width;
        ne.last_h = height;

        if hist[0] > 10 && hist[BINS - 1] > (hist[0] >> 2) {
            hist[0] = 0;
            hist[1] >>= 2;
            hist[2] >>= 2;
            hist[3] >>= 2;
            hist[4] >>= 1;
            hist[5] >>= 1;
            hist[6] = 3u32.wrapping_mul(hist[6]) >> 1;
            hist[BINS - 1] >>= 1;
        }

        let mut hist_avg = [0u32; BINS];
        let mut max_bin = 0u32;
        let mut max_bin_count = 0u32;
        for bin_cnt in 0..BINS {
            hist_avg[bin_cnt] = if bin_cnt == 0 {
                hist[0]
                    .wrapping_add(hist[1])
                    .wrapping_add(hist[2])
                    .wrapping_div(3)
            } else if bin_cnt == BINS - 1 {
                hist[BINS - 1] >> 2
            } else if bin_cnt == BINS - 2 {
                hist[bin_cnt - 1]
                    .wrapping_add(2u32.wrapping_mul(hist[bin_cnt]))
                    .wrapping_add(hist[bin_cnt + 1] >> 1)
                    .wrapping_add(2)
                    >> 2
            } else {
                hist[bin_cnt - 1]
                    .wrapping_add(2u32.wrapping_mul(hist[bin_cnt]))
                    .wrapping_add(hist[bin_cnt + 1])
                    .wrapping_add(2)
                    >> 2
            };
            if hist_avg[bin_cnt] > max_bin_count {
                max_bin_count = hist_avg[bin_cnt];
                max_bin = bin_cnt as u32;
            }
        }

        ne.value = (((3 * ne.value) as u32).wrapping_add(max_bin.wrapping_mul(40)) >> 2) as i32;
        if ne.level < kMedium && ne.value > ne.adapt_thresh {
            ne.count = ne.num_frames_estimate;
        } else {
            ne.count += 1;
        }
        if ne.count == ne.num_frames_estimate {
            ne.num_frames_estimate = 30;
            ne.count = 0;
            ne.level = noise_estimate_extract_level(ne.value, ne.thresh);
        }
    }
}

// SAFETY: caller guarantees `ne` is valid for writes (it may be uninitialized).
pub unsafe extern "C-unwind" fn av1_noise_estimate_init(
    ne: *mut NOISE_ESTIMATE,
    width: i32,
    height: i32,
) {
    ne.write(core::noise_estimate_init(width, height));
}

// SAFETY: caller guarantees `ne` points to an initialized `NOISE_ESTIMATE`.
pub unsafe extern "C-unwind" fn av1_noise_estimate_extract_level(
    ne: *mut NOISE_ESTIMATE,
) -> NOISE_LEVEL {
    core::noise_estimate_extract_level((*ne).value, (*ne).thresh)
}

// SAFETY: caller guarantees `cpi` points to an initialized `AV1_COMP` with valid
// `common.seq_params`, `ppi`, `source`, `consec_zero_mv` (at least
// `(mi_rows * mi_cols) >> 2` initialized entries when active), and valid
// `last_source` y-plane when non-null.
pub unsafe extern "C-unwind" fn av1_update_noise_estimate(cpi: *mut AV1_COMP) {
    let resize_pending = is_frame_resize_pending(cpi) != 0;
    let cm = &raw const (*cpi).common;
    let mi_rows = (*cm).mi_params.mi_rows;
    let mi_cols = (*cm).mi_params.mi_cols;
    let width = (*cm).width;
    let height = (*cm).height;
    let enabled = core::should_enable_noise_estimation(
        i32::from((*(*cm).seq_params).use_highbitdepth),
        (*cpi).oxcf.pass,
        (*cpi).oxcf.rc_cfg.mode,
        (*cpi).oxcf.q_cfg.aq_mode,
        (*cpi).oxcf.speed,
        resize_pending,
        (*(*cpi).ppi).use_svc,
        (*cpi).oxcf.tune_cfg.content,
        width,
        height,
    );

    let ne = &mut (*cpi).noise_estimate;
    ne.enabled = enabled;

    let last_source = (*cpi).last_source;
    let frame_counter = if (*cpi).svc.number_spatial_layers > 1 {
        (*cpi).svc.current_superframe as i32
    } else {
        (*cm).current_frame.frame_number as i32
    };

    if ne.enabled == 0
        || frame_counter % core::FRAME_PERIOD != 0
        || last_source.is_null()
        || ((*cpi).svc.number_spatial_layers == 1 && (ne.last_w != width || ne.last_h != height))
    {
        if !last_source.is_null() {
            ne.last_w = width;
            ne.last_h = height;
        }
        return;
    }

    let low_res = width <= 352 && height <= 288;
    if frame_counter > 60
        && (*cpi).svc.num_encoded_top_layer > 1
        && (*cpi).rc.frames_since_key > (*cpi).svc.number_spatial_layers
        && (*cpi).svc.spatial_layer_id == (*cpi).svc.number_spatial_layers - 1
        && (*cpi).rc.avg_frame_low_motion < if low_res { 60 } else { 40 }
    {
        ne.level = kLowLow;
        ne.count = 0;
        ne.num_frames_estimate = 10;
        return;
    }

    let mut hist = [0u32; MAX_VAR_HIST_BINS as usize];
    let half_cols = (mi_cols >> 1) as usize;
    let consec_len = ((mi_rows * mi_cols) >> 2) as usize;
    let consec_zero_mv = if consec_len > 0 {
        ::core::slice::from_raw_parts((*cpi).consec_zero_mv, consec_len)
    } else {
        &[]
    };
    let frame_low_motion = core::is_frame_low_motion(consec_zero_mv, mi_rows, mi_cols);
    let high_source_sad = (*cpi).rc.high_source_sad != 0;

    if frame_low_motion && !high_source_sad {
        let src_y_base = (*(*cpi).source).c2rust_unnamed_4.c2rust_unnamed.y_buffer;
        let src_ystride = (*(*cpi).source).c2rust_unnamed_3.c2rust_unnamed.y_stride;
        let last_src_y_base = (*last_source).c2rust_unnamed_4.c2rust_unnamed.y_buffer;
        let last_src_ystride = (*last_source).c2rust_unnamed_3.c2rust_unnamed.y_stride;
        let vf = (*(*cpi).ppi).fn_ptr[BLOCK_16X16 as usize]
            .vf
            .expect("non-null function pointer");

        let mut mi_row = 0i32;
        while mi_row < mi_rows - 3 {
            let mut mi_col = 0i32;
            while mi_col < mi_cols - 3 {
                let consec_zeromv =
                    core::min_consec_zeromv_16x16(consec_zero_mv, mi_row, mi_col, half_cols);
                if consec_zeromv > core::THRESH_CONSEC_ZEROMV {
                    let src_y = src_y_base.offset(
                        ((mi_row as isize) * 4) * (src_ystride as isize) + (mi_col as isize) * 4,
                    );
                    let last_src_y = last_src_y_base.offset(
                        ((mi_row as isize) * 4) * (last_src_ystride as isize)
                            + (mi_col as isize) * 4,
                    );
                    let mut sse = 0u32;
                    let variance = vf(
                        src_y,
                        src_ystride,
                        last_src_y,
                        last_src_ystride,
                        &raw mut sse,
                    );
                    core::record_variance_bin(&mut hist, variance);
                }
                mi_col += 8;
            }
            mi_row += 8;
        }
    }

    core::finalize_noise_estimate(ne, &mut hist, width, height);
}

#[cfg(test)]
mod tests {
    use ::core::mem::MaybeUninit;

    use super::*;

    #[test]
    fn noise_estimate_init_tiers_and_uninit_write() {
        for (w, h, exp_thresh, exp_level) in [
            (320, 240, 90, kLowLow),
            (640, 360, 115, kLowLow),
            (1280, 720, 140, kLow),
            (1920, 1080, 200, kLow),
        ] {
            let mut slot = MaybeUninit::<NOISE_ESTIMATE>::uninit();
            unsafe { av1_noise_estimate_init(slot.as_mut_ptr(), w, h) };
            let ne = unsafe { slot.assume_init() };
            assert_eq!(ne.thresh, exp_thresh);
            assert_eq!(ne.adapt_thresh, (3 * exp_thresh) >> 1);
            assert_eq!(ne.level, exp_level);
            assert_eq!(ne.num_frames_estimate, 15);
            assert_eq!(ne.enabled, 0);
        }
    }

    #[test]
    fn noise_estimate_extract_level_thresholds() {
        let mut ne = core::noise_estimate_init(1280, 720);
        assert_eq!(ne.thresh, 140);
        for (val, expected) in [
            (70, kLowLow),
            (71, kLow),
            (140, kLow),
            (141, kMedium),
            (280, kMedium),
            (281, kHigh),
        ] {
            ne.value = val;
            assert_eq!(
                unsafe { av1_noise_estimate_extract_level(&raw mut ne) },
                expected
            );
        }
    }

    #[test]
    fn finalize_noise_estimate_smooths_and_adapts_level() {
        let mut ne = core::noise_estimate_init(640, 360);
        ne.value = 160;
        let mut hist = [0u32; MAX_VAR_HIST_BINS as usize];
        hist[0] = 20;
        hist[MAX_VAR_HIST_BINS as usize - 1] = 10;
        hist[6] = 100;
        core::finalize_noise_estimate(&mut ne, &mut hist, 640, 360);
        // After spike adjustment hist[6] = 150, max_bin = 6, value = (3*160 + 240) >> 2 = 180 > adapt_thresh (172).
        assert_eq!(ne.last_w, 640);
        assert_eq!(ne.last_h, 360);
        assert_eq!(ne.value, 180);
        assert_eq!(ne.count, 0);
        assert_eq!(ne.num_frames_estimate, 30);
        assert_eq!(ne.level, kMedium);
    }
}
