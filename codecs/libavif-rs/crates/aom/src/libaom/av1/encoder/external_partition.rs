/*
 * Copyright (c) 2021, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/external_partition.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::av1::encoder::types::*;
use crate::platform::c_assert;
use crate::types::*;
use libc::memset;

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_ext_part_create")]
pub unsafe extern "C-unwind" fn av1_ext_part_create(
    funcs: aom_ext_part_funcs_t,
    config: aom_ext_part_config_t,
    ext_part_controller: *mut ExtPartController,
) -> aom_codec_err_t {
    if ext_part_controller.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    (*ext_part_controller).funcs = funcs;
    (*ext_part_controller).config = config;
    let status: aom_ext_part_status_t = ((*ext_part_controller).funcs.create_model)
        .expect("non-null function pointer")(
        (*ext_part_controller).funcs.priv_0,
        &raw mut (*ext_part_controller).config,
        &raw mut (*ext_part_controller).model,
    ) as aom_ext_part_status_t;
    if status as u32 == AOM_EXT_PART_ERROR as i32 as u32 {
        return AOM_CODEC_ERROR;
    } else if status as u32 == AOM_EXT_PART_TEST as i32 as u32 {
        (*ext_part_controller).test_mode = 1;
        (*ext_part_controller).ready = 0;
        return AOM_CODEC_OK;
    }
    c_assert!(
        status as u32 == AOM_EXT_PART_OK as i32 as u32,
        c"status == AOM_EXT_PART_OK",
        c"upstream/aom/av1/encoder/external_partition.c",
        36,
        c"av1_ext_part_create"
    );
    (*ext_part_controller).ready = 1;
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ext_part_init(
    ext_part_controller: *mut ExtPartController,
) -> aom_codec_err_t {
    if ext_part_controller.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    memset(
        ext_part_controller as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<ExtPartController>() as usize,
    );
    return AOM_CODEC_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_ext_part_delete")]
pub unsafe extern "C-unwind" fn av1_ext_part_delete(
    ext_part_controller: *mut ExtPartController,
) -> aom_codec_err_t {
    if ext_part_controller.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*ext_part_controller).ready != 0 {
        let status: aom_ext_part_status_t = ((*ext_part_controller).funcs.delete_model)
            .expect("non-null function pointer")(
            (*ext_part_controller).model
        ) as aom_ext_part_status_t;
        if status as u32 != AOM_EXT_PART_OK as i32 as u32 {
            return AOM_CODEC_ERROR;
        }
    }
    return ext_part_init(ext_part_controller);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_ext_part_get_partition_decision"
)]
pub unsafe extern "C-unwind" fn av1_ext_part_get_partition_decision(
    ext_part_controller: *mut ExtPartController,
    decision: *mut aom_partition_decision_t,
) -> bool {
    c_assert!(
        !ext_part_controller.is_null(),
        c"ext_part_controller != NULL",
        c"upstream/aom/av1/encoder/external_partition.c",
        65,
        c"av1_ext_part_get_partition_decision"
    );
    c_assert!(
        (*ext_part_controller).ready != 0,
        c"ext_part_controller->ready",
        c"upstream/aom/av1/encoder/external_partition.c",
        66,
        c"av1_ext_part_get_partition_decision"
    );
    c_assert!(
        !decision.is_null(),
        c"decision != NULL",
        c"upstream/aom/av1/encoder/external_partition.c",
        67,
        c"av1_ext_part_get_partition_decision"
    );
    let status: aom_ext_part_status_t = ((*ext_part_controller).funcs.get_partition_decision)
        .expect("non-null function pointer")(
        (*ext_part_controller).model, decision
    ) as aom_ext_part_status_t;
    if status as u32 != AOM_EXT_PART_OK as i32 as u32 {
        return 0 != 0;
    }
    return 1 != 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_ext_part_send_features"
)]
pub unsafe extern "C-unwind" fn av1_ext_part_send_features(
    ext_part_controller: *mut ExtPartController,
    features: *const aom_partition_features_t,
) -> bool {
    c_assert!(
        !ext_part_controller.is_null(),
        c"ext_part_controller != NULL",
        c"upstream/aom/av1/encoder/external_partition.c",
        77,
        c"av1_ext_part_send_features"
    );
    c_assert!(
        (*ext_part_controller).ready != 0,
        c"ext_part_controller->ready",
        c"upstream/aom/av1/encoder/external_partition.c",
        78,
        c"av1_ext_part_send_features"
    );
    c_assert!(
        !features.is_null(),
        c"features != NULL",
        c"upstream/aom/av1/encoder/external_partition.c",
        79,
        c"av1_ext_part_send_features"
    );
    let status: aom_ext_part_status_t = ((*ext_part_controller).funcs.send_features)
        .expect("non-null function pointer")(
        (*ext_part_controller).model, features
    ) as aom_ext_part_status_t;
    if status as u32 != AOM_EXT_PART_OK as i32 as u32 {
        return 0 != 0;
    }
    return 1 != 0;
}
