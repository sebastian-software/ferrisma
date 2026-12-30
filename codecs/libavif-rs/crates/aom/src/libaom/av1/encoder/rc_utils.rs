/*
 * Copyright (c) 2022, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/rc_utils.h: the functions and tables that more than one module uses.

use crate::av1::encoder::svc_layercontext::av1_svc_check_reset_layer_rc_flag;
use crate::av1::encoder::types::*;

#[forbid(unsafe_code)]
mod core_impl {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct PrimaryRcBufferSizes {
        pub(super) starting_buffer_level: i64,
        pub(super) optimal_buffer_level: i64,
        pub(super) maximum_buffer_size: i64,
        pub(super) bits_off_target: i64,
        pub(super) buffer_level: i64,
    }

    #[inline]
    pub(super) fn gfu_boost_projection_factor(
        min_factor: f64,
        max_factor: f64,
        frame_count: i32,
    ) -> f64 {
        let mut factor: f64 = (frame_count as f64).sqrt();
        factor = if factor < max_factor {
            factor
        } else {
            max_factor
        };
        factor = if factor > min_factor {
            factor
        } else {
            min_factor
        };
        200.0f64 + 10.0f64 * factor
    }

    #[inline]
    pub(super) fn should_reset_rc(avg_frame_bandwidth: i32, prev_avg_frame_bandwidth: i32) -> bool {
        avg_frame_bandwidth / 3 > (prev_avg_frame_bandwidth >> 1)
            || avg_frame_bandwidth < (prev_avg_frame_bandwidth >> 1)
    }

    #[inline]
    pub(super) fn compute_primary_rc_buffer_sizes(
        bandwidth: i64,
        starting: i64,
        optimal: i64,
        maximum: i64,
        cur_bits_off_target: i64,
        cur_buffer_level: i64,
    ) -> PrimaryRcBufferSizes {
        let starting_buffer_level = starting * bandwidth / 1000i64;
        let optimal_buffer_level = if optimal == 0i64 {
            bandwidth / 8i64
        } else {
            optimal * bandwidth / 1000i64
        };
        let maximum_buffer_size = if maximum == 0i64 {
            bandwidth / 8i64
        } else {
            maximum * bandwidth / 1000i64
        };
        let bits_off_target = if cur_bits_off_target < maximum_buffer_size {
            cur_bits_off_target
        } else {
            maximum_buffer_size
        };
        let buffer_level = if cur_buffer_level < maximum_buffer_size {
            cur_buffer_level
        } else {
            maximum_buffer_size
        };
        PrimaryRcBufferSizes {
            starting_buffer_level,
            optimal_buffer_level,
            maximum_buffer_size,
            bits_off_target,
            buffer_level,
        }
    }
}

#[inline]
pub(crate) extern "C-unwind" fn av1_get_gfu_boost_projection_factor(
    min_factor: f64,
    max_factor: f64,
    frame_count: i32,
) -> f64 {
    core_impl::gfu_boost_projection_factor(min_factor, max_factor, frame_count)
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with a valid `ppi`
// pointer and initialized `common.current_frame.frame_number`, `svc.number_spatial_layers`,
// `ppi->use_svc`, `rc`, and `ppi->p_rc` rate-control fields.
#[inline]
pub(crate) unsafe extern "C-unwind" fn check_reset_rc_flag(cpi: *mut AV1_COMP) {
    let ppi = (&raw const (*cpi).ppi).read();
    let frame_number = (&raw const (*cpi).common.current_frame.frame_number).read();
    let num_spatial_layers = (&raw const (*cpi).svc.number_spatial_layers).read();
    if frame_number > num_spatial_layers as u32 {
        if (&raw const (*ppi).use_svc).read() != 0 {
            av1_svc_check_reset_layer_rc_flag(cpi);
        } else {
            let avg_bw = (&raw const (*cpi).rc.avg_frame_bandwidth).read();
            let prev_avg_bw = (&raw const (*cpi).rc.prev_avg_frame_bandwidth).read();
            if core_impl::should_reset_rc(avg_bw, prev_avg_bw) {
                let optimal = (&raw const (*ppi).p_rc.optimal_buffer_level).read();
                (&raw mut (*cpi).rc.rc_1_frame).write(0);
                (&raw mut (*cpi).rc.rc_2_frame).write(0);
                (&raw mut (*ppi).p_rc.bits_off_target).write(optimal);
                (&raw mut (*ppi).p_rc.buffer_level).write(optimal);
            }
        }
    }
}

// SAFETY: caller guarantees `oxcf` points to a valid `AV1EncoderConfig` with
// initialized `rc_cfg` buffer parameters and `ppi` points to a valid `AV1_PRIMARY`
// with initialized `p_rc.bits_off_target` and `p_rc.buffer_level`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn set_primary_rc_buffer_sizes(
    oxcf: *const AV1EncoderConfig,
    ppi: *mut AV1_PRIMARY,
) {
    let sizes = core_impl::compute_primary_rc_buffer_sizes(
        (&raw const (*oxcf).rc_cfg.target_bandwidth).read(),
        (&raw const (*oxcf).rc_cfg.starting_buffer_level_ms).read(),
        (&raw const (*oxcf).rc_cfg.optimal_buffer_level_ms).read(),
        (&raw const (*oxcf).rc_cfg.maximum_buffer_size_ms).read(),
        (&raw const (*ppi).p_rc.bits_off_target).read(),
        (&raw const (*ppi).p_rc.buffer_level).read(),
    );
    (&raw mut (*ppi).p_rc.starting_buffer_level).write(sizes.starting_buffer_level);
    (&raw mut (*ppi).p_rc.optimal_buffer_level).write(sizes.optimal_buffer_level);
    (&raw mut (*ppi).p_rc.maximum_buffer_size).write(sizes.maximum_buffer_size);
    (&raw mut (*ppi).p_rc.bits_off_target).write(sizes.bits_off_target);
    (&raw mut (*ppi).p_rc.buffer_level).write(sizes.buffer_level);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gfu_boost_projection_clamps_without_panicking() {
        assert_eq!(av1_get_gfu_boost_projection_factor(4.0, 10.0, 1), 240.0);
        assert_eq!(av1_get_gfu_boost_projection_factor(4.0, 10.0, 64), 280.0);
        assert_eq!(av1_get_gfu_boost_projection_factor(4.0, 10.0, 400), 300.0);
        // Inverted bounds follow C's sequential min-then-max order.
        assert_eq!(av1_get_gfu_boost_projection_factor(10.0, 4.0, 25), 300.0);
    }

    #[test]
    fn primary_rc_buffer_sizes_handles_zero_and_clamping() {
        let sizes = core_impl::compute_primary_rc_buffer_sizes(800_000, 600, 0, 0, 500_000, 50_000);
        assert_eq!(sizes.starting_buffer_level, 480_000);
        assert_eq!(sizes.optimal_buffer_level, 100_000);
        assert_eq!(sizes.maximum_buffer_size, 100_000);
        assert_eq!(sizes.bits_off_target, 100_000);
        assert_eq!(sizes.buffer_level, 50_000);

        assert!(core_impl::should_reset_rc(1000, 200));
        assert!(core_impl::should_reset_rc(100, 500));
        assert!(!core_impl::should_reset_rc(500, 500));
    }
}
