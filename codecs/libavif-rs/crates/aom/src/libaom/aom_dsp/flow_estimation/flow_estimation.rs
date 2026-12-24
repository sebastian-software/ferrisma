/*
 * Copyright (c) 2016, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/aom_dsp/flow_estimation/flow_estimation.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_dsp::flow_estimation::corner_match::av1_compute_global_motion_feature_match;
use crate::aom_dsp::flow_estimation::disflow::av1_compute_global_motion_disflow;
use crate::types::*;

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_kIdentityParams")]
pub static kIdentityParams: [f64; 6] = [0.0f64, 0.0f64, 1.0f64, 0.0f64, 0.0f64, 1.0f64];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_compute_global_motion"
)]
pub unsafe extern "C-unwind" fn aom_compute_global_motion(
    type_0: TransformationType,
    src: *mut YV12_BUFFER_CONFIG,
    ref_0: *mut YV12_BUFFER_CONFIG,
    bit_depth: i32,
    gm_method: GlobalMotionMethod,
    downsample_level: i32,
    motion_models: *mut MotionModel,
    num_motion_models: i32,
    mem_alloc_failed: *mut bool,
) -> bool {
    match gm_method as u32 {
        0 => {
            return av1_compute_global_motion_feature_match(
                type_0,
                src,
                ref_0,
                bit_depth,
                downsample_level,
                motion_models,
                num_motion_models,
                mem_alloc_failed,
            );
        }
        1 => {
            return av1_compute_global_motion_disflow(
                type_0,
                src,
                ref_0,
                bit_depth,
                downsample_level,
                motion_models,
                num_motion_models,
                mem_alloc_failed,
            );
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"Unknown global motion estimation type\"\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/aom_dsp/flow_estimation/flow_estimation.c\0" as *const u8
                        as *const core::ffi::c_char,
                    49 as u32,
                    (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                        *b"aom_compute_global_motion\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    }
    return 0 != 0;
}
