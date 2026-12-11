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

// Mechanically translated from upstream/aom/av1/encoder/external_partition.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.
pub type size_t = usize;
pub type int64_t = i64;
pub type aom_codec_err_t = core::ffi::c_uint;
pub const AOM_CODEC_LIST_END: aom_codec_err_t = 9;
pub const AOM_CODEC_INVALID_PARAM: aom_codec_err_t = 8;
pub const AOM_CODEC_CORRUPT_FRAME: aom_codec_err_t = 7;
pub const AOM_CODEC_UNSUP_FEATURE: aom_codec_err_t = 6;
pub const AOM_CODEC_UNSUP_BITSTREAM: aom_codec_err_t = 5;
pub const AOM_CODEC_INCAPABLE: aom_codec_err_t = 4;
pub const AOM_CODEC_ABI_MISMATCH: aom_codec_err_t = 3;
pub const AOM_CODEC_MEM_ERROR: aom_codec_err_t = 2;
pub const AOM_CODEC_ERROR: aom_codec_err_t = 1;
pub const AOM_CODEC_OK: aom_codec_err_t = 0;
pub type aom_ext_part_model_t = *mut core::ffi::c_void;
pub type aom_ext_part_decision_mode = core::ffi::c_uint;
pub const AOM_EXT_PART_RECURSIVE: aom_ext_part_decision_mode = 1;
pub const AOM_EXT_PART_WHOLE_TREE: aom_ext_part_decision_mode = 0;
pub type aom_ext_part_decision_mode_t = aom_ext_part_decision_mode;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_ext_part_config {
    pub superblock_size: core::ffi::c_int,
}
pub type aom_ext_part_config_t = aom_ext_part_config;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_partition_features_before_none {
    pub f: [core::ffi::c_float; 17],
    pub f_part2: [core::ffi::c_float; 25],
}
pub type aom_partition_features_before_none_t = aom_partition_features_before_none;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_partition_features_none {
    pub f: [core::ffi::c_float; 4],
    pub f_terminate: [core::ffi::c_float; 28],
}
pub type aom_partition_features_none_t = aom_partition_features_none;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_partition_features_split {
    pub f_terminate: [core::ffi::c_float; 31],
    pub f_prune_rect: [core::ffi::c_float; 9],
}
pub type aom_partition_features_split_t = aom_partition_features_split;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_partition_features_rect {
    pub f: [core::ffi::c_float; 10],
}
pub type aom_partition_features_rect_t = aom_partition_features_rect;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_partition_features_ab {
    pub f: [core::ffi::c_float; 18],
}
pub type aom_partition_features_ab_t = aom_partition_features_ab;
pub type AOM_EXT_PART_FEATURE_ID = core::ffi::c_uint;
pub const AOM_EXT_PART_FEATURE_AFTER_AB: AOM_EXT_PART_FEATURE_ID = 7;
pub const AOM_EXT_PART_FEATURE_AFTER_RECT: AOM_EXT_PART_FEATURE_ID = 6;
pub const AOM_EXT_PART_FEATURE_AFTER_SPLIT_PART2: AOM_EXT_PART_FEATURE_ID = 5;
pub const AOM_EXT_PART_FEATURE_AFTER_SPLIT: AOM_EXT_PART_FEATURE_ID = 4;
pub const AOM_EXT_PART_FEATURE_AFTER_NONE_PART2: AOM_EXT_PART_FEATURE_ID = 3;
pub const AOM_EXT_PART_FEATURE_AFTER_NONE: AOM_EXT_PART_FEATURE_ID = 2;
pub const AOM_EXT_PART_FEATURE_BEFORE_NONE_PART2: AOM_EXT_PART_FEATURE_ID = 1;
pub const AOM_EXT_PART_FEATURE_BEFORE_NONE: AOM_EXT_PART_FEATURE_ID = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_sb_tpl_features {
    pub available: core::ffi::c_int,
    pub tpl_unit_length: core::ffi::c_int,
    pub num_units: core::ffi::c_int,
    pub intra_cost: [int64_t; 64],
    pub inter_cost: [int64_t; 64],
    pub mc_dep_cost: [int64_t; 64],
}
pub type aom_sb_tpl_features_t = aom_sb_tpl_features;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_sb_simple_motion_features {
    pub unit_length: core::ffi::c_int,
    pub num_units: core::ffi::c_int,
    pub block_sse: [core::ffi::c_int; 64],
    pub block_var: [core::ffi::c_int; 64],
}
pub type aom_sb_simple_motion_features_t = aom_sb_simple_motion_features;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_sb_features {
    pub motion_features: aom_sb_simple_motion_features_t,
    pub tpl_features: aom_sb_tpl_features_t,
}
pub type aom_sb_features_t = aom_sb_features;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_partition_features {
    pub id: AOM_EXT_PART_FEATURE_ID,
    pub before_part_none: aom_partition_features_before_none_t,
    pub after_part_none: aom_partition_features_none_t,
    pub after_part_split: aom_partition_features_split_t,
    pub after_part_rect: aom_partition_features_rect_t,
    pub after_part_ab: aom_partition_features_ab_t,
    pub sb_features: aom_sb_features_t,
    pub mi_row: core::ffi::c_int,
    pub mi_col: core::ffi::c_int,
    pub frame_width: core::ffi::c_int,
    pub frame_height: core::ffi::c_int,
    pub block_size: core::ffi::c_int,
    pub valid_partition_types: core::ffi::c_int,
    pub update_type: core::ffi::c_int,
    pub qindex: core::ffi::c_int,
    pub rdmult: core::ffi::c_int,
    pub pyramid_level: core::ffi::c_int,
    pub has_above_block: core::ffi::c_int,
    pub above_block_width: core::ffi::c_int,
    pub above_block_height: core::ffi::c_int,
    pub has_left_block: core::ffi::c_int,
    pub left_block_width: core::ffi::c_int,
    pub left_block_height: core::ffi::c_int,
    pub block_sse: core::ffi::c_uint,
    pub block_var: core::ffi::c_uint,
    pub sub_block_sse: [core::ffi::c_uint; 4],
    pub sub_block_var: [core::ffi::c_uint; 4],
    pub horz_block_sse: [core::ffi::c_uint; 2],
    pub horz_block_var: [core::ffi::c_uint; 2],
    pub vert_block_sse: [core::ffi::c_uint; 2],
    pub vert_block_var: [core::ffi::c_uint; 2],
    pub tpl_intra_cost: int64_t,
    pub tpl_inter_cost: int64_t,
    pub tpl_mc_dep_cost: int64_t,
}
pub type aom_partition_features_t = aom_partition_features;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_partition_decision {
    pub is_final_decision: core::ffi::c_int,
    pub num_nodes: core::ffi::c_int,
    pub partition_decision: [core::ffi::c_int; 2048],
    pub current_decision: core::ffi::c_int,
    pub terminate_partition_search: core::ffi::c_int,
    pub partition_none_allowed: core::ffi::c_int,
    pub partition_rect_allowed: [core::ffi::c_int; 2],
    pub do_rectangular_split: core::ffi::c_int,
    pub do_square_split: core::ffi::c_int,
    pub prune_rect_part: [core::ffi::c_int; 2],
    pub horza_partition_allowed: core::ffi::c_int,
    pub horzb_partition_allowed: core::ffi::c_int,
    pub verta_partition_allowed: core::ffi::c_int,
    pub vertb_partition_allowed: core::ffi::c_int,
    pub partition_horz4_allowed: core::ffi::c_int,
    pub partition_vert4_allowed: core::ffi::c_int,
}
pub type aom_partition_decision_t = aom_partition_decision;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_partition_stats {
    pub rate: core::ffi::c_int,
    pub dist: int64_t,
    pub rdcost: int64_t,
}
pub type aom_partition_stats_t = aom_partition_stats;
pub type aom_ext_part_status = core::ffi::c_uint;
pub const AOM_EXT_PART_TEST: aom_ext_part_status = 2;
pub const AOM_EXT_PART_ERROR: aom_ext_part_status = 1;
pub const AOM_EXT_PART_OK: aom_ext_part_status = 0;
pub type aom_ext_part_status_t = aom_ext_part_status;
pub type aom_ext_part_create_model_fn_t = Option<
    unsafe extern "C-unwind" fn(
        *mut core::ffi::c_void,
        *const aom_ext_part_config_t,
        *mut aom_ext_part_model_t,
    ) -> aom_ext_part_status_t,
>;
pub type aom_ext_part_send_features_fn_t = Option<
    unsafe extern "C-unwind" fn(
        aom_ext_part_model_t,
        *const aom_partition_features_t,
    ) -> aom_ext_part_status_t,
>;
pub type aom_ext_part_get_decision_fn_t = Option<
    unsafe extern "C-unwind" fn(
        aom_ext_part_model_t,
        *mut aom_partition_decision_t,
    ) -> aom_ext_part_status_t,
>;
pub type aom_ext_part_send_partition_stats_fn_t = Option<
    unsafe extern "C-unwind" fn(
        aom_ext_part_model_t,
        *const aom_partition_stats_t,
    ) -> aom_ext_part_status_t,
>;
pub type aom_ext_part_delete_model_fn_t = Option<
    unsafe extern "C-unwind" fn(aom_ext_part_model_t) -> aom_ext_part_status_t,
>;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_ext_part_funcs {
    pub create_model: aom_ext_part_create_model_fn_t,
    pub send_features: aom_ext_part_send_features_fn_t,
    pub get_partition_decision: aom_ext_part_get_decision_fn_t,
    pub send_partition_stats: aom_ext_part_send_partition_stats_fn_t,
    pub delete_model: aom_ext_part_delete_model_fn_t,
    pub decision_mode: aom_ext_part_decision_mode_t,
    pub priv_0: *mut core::ffi::c_void,
}
pub type aom_ext_part_funcs_t = aom_ext_part_funcs;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct ExtPartController {
    pub ready: core::ffi::c_int,
    pub test_mode: core::ffi::c_int,
    pub config: aom_ext_part_config_t,
    pub model: aom_ext_part_model_t,
    pub funcs: aom_ext_part_funcs_t,
}
pub const NULL: *mut core::ffi::c_void = 0 as *mut core::ffi::c_void;
pub const true_0: core::ffi::c_int = 1 as core::ffi::c_int;
pub const false_0: core::ffi::c_int = 0 as core::ffi::c_int;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_ext_part_create")]
pub unsafe extern "C-unwind" fn av1_ext_part_create(
    mut funcs: aom_ext_part_funcs_t,
    mut config: aom_ext_part_config_t,
    mut ext_part_controller: *mut ExtPartController,
) -> aom_codec_err_t {
    if ext_part_controller.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    (*ext_part_controller).funcs = funcs;
    (*ext_part_controller).config = config;
    let status: aom_ext_part_status_t = ((*ext_part_controller).funcs.create_model)
        .expect(
            "non-null function pointer",
        )(
        (*ext_part_controller).funcs.priv_0,
        &raw mut (*ext_part_controller).config,
        &raw mut (*ext_part_controller).model,
    ) as aom_ext_part_status_t;
    if status as core::ffi::c_uint
        == AOM_EXT_PART_ERROR as core::ffi::c_int as core::ffi::c_uint
    {
        return AOM_CODEC_ERROR
    } else if status as core::ffi::c_uint
        == AOM_EXT_PART_TEST as core::ffi::c_int as core::ffi::c_uint
    {
        (*ext_part_controller).test_mode = 1 as core::ffi::c_int;
        (*ext_part_controller).ready = 0 as core::ffi::c_int;
        return AOM_CODEC_OK;
    }
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(status as core::ffi::c_uint
            == AOM_EXT_PART_OK as core::ffi::c_int as core::ffi::c_uint)
    {
        crate::platform::ferrisma_assert_fail(
            b"status == AOM_EXT_PART_OK\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/external_partition.c\0" as *const u8
                as *const core::ffi::c_char,
            36 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 20],
                [core::ffi::c_char; 20],
            >(*b"av1_ext_part_create\0"))
                .as_ptr(),
        );
    } else {};
    (*ext_part_controller).ready = 1 as core::ffi::c_int;
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ext_part_init(
    mut ext_part_controller: *mut ExtPartController,
) -> aom_codec_err_t {
    if ext_part_controller.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    memset(
        ext_part_controller as *mut core::ffi::c_void,
        0 as core::ffi::c_int,
        ::core::mem::size_of::<ExtPartController>() as size_t,
    );
    return AOM_CODEC_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_ext_part_delete")]
pub unsafe extern "C-unwind" fn av1_ext_part_delete(
    mut ext_part_controller: *mut ExtPartController,
) -> aom_codec_err_t {
    if ext_part_controller.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*ext_part_controller).ready != 0 {
        let status: aom_ext_part_status_t = ((*ext_part_controller).funcs.delete_model)
            .expect("non-null function pointer")((*ext_part_controller).model)
            as aom_ext_part_status_t;
        if status as core::ffi::c_uint
            != AOM_EXT_PART_OK as core::ffi::c_int as core::ffi::c_uint
        {
            return AOM_CODEC_ERROR;
        }
    }
    return ext_part_init(ext_part_controller);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_ext_part_get_partition_decision")]
pub unsafe extern "C-unwind" fn av1_ext_part_get_partition_decision(
    mut ext_part_controller: *mut ExtPartController,
    mut decision: *mut aom_partition_decision_t,
) -> bool {
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && ext_part_controller.is_null()
    {
        crate::platform::ferrisma_assert_fail(
            b"ext_part_controller != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/external_partition.c\0" as *const u8
                as *const core::ffi::c_char,
            65 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 36],
                [core::ffi::c_char; 36],
            >(*b"av1_ext_part_get_partition_decision\0"))
                .as_ptr(),
        );
    } else {};
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && (*ext_part_controller).ready == 0
    {
        crate::platform::ferrisma_assert_fail(
            b"ext_part_controller->ready\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/external_partition.c\0" as *const u8
                as *const core::ffi::c_char,
            66 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 36],
                [core::ffi::c_char; 36],
            >(*b"av1_ext_part_get_partition_decision\0"))
                .as_ptr(),
        );
    } else {};
    if cfg!(debug_assertions) as core::ffi::c_int != 0 && decision.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"decision != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/external_partition.c\0" as *const u8
                as *const core::ffi::c_char,
            67 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 36],
                [core::ffi::c_char; 36],
            >(*b"av1_ext_part_get_partition_decision\0"))
                .as_ptr(),
        );
    } else {};
    let status: aom_ext_part_status_t = ((*ext_part_controller)
        .funcs
        .get_partition_decision)
        .expect("non-null function pointer")((*ext_part_controller).model, decision)
        as aom_ext_part_status_t;
    if status as core::ffi::c_uint
        != AOM_EXT_PART_OK as core::ffi::c_int as core::ffi::c_uint
    {
        return false_0 != 0;
    }
    return true_0 != 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_ext_part_send_features")]
pub unsafe extern "C-unwind" fn av1_ext_part_send_features(
    mut ext_part_controller: *mut ExtPartController,
    mut features: *const aom_partition_features_t,
) -> bool {
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && ext_part_controller.is_null()
    {
        crate::platform::ferrisma_assert_fail(
            b"ext_part_controller != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/external_partition.c\0" as *const u8
                as *const core::ffi::c_char,
            77 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 27],
                [core::ffi::c_char; 27],
            >(*b"av1_ext_part_send_features\0"))
                .as_ptr(),
        );
    } else {};
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && (*ext_part_controller).ready == 0
    {
        crate::platform::ferrisma_assert_fail(
            b"ext_part_controller->ready\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/external_partition.c\0" as *const u8
                as *const core::ffi::c_char,
            78 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 27],
                [core::ffi::c_char; 27],
            >(*b"av1_ext_part_send_features\0"))
                .as_ptr(),
        );
    } else {};
    if cfg!(debug_assertions) as core::ffi::c_int != 0 && features.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"features != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/external_partition.c\0" as *const u8
                as *const core::ffi::c_char,
            79 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 27],
                [core::ffi::c_char; 27],
            >(*b"av1_ext_part_send_features\0"))
                .as_ptr(),
        );
    } else {};
    let status: aom_ext_part_status_t = ((*ext_part_controller).funcs.send_features)
        .expect("non-null function pointer")((*ext_part_controller).model, features)
        as aom_ext_part_status_t;
    if status as core::ffi::c_uint
        != AOM_EXT_PART_OK as core::ffi::c_int as core::ffi::c_uint
    {
        return false_0 != 0;
    }
    return true_0 != 0;
}

extern "C" {
    fn memset(
        destination: *mut core::ffi::c_void,
        value: core::ffi::c_int,
        size: size_t,
    ) -> *mut core::ffi::c_void;
}
