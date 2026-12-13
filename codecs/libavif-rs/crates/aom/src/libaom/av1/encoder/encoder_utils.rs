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

// Mechanically translated from upstream/aom/av1/encoder/encoder_utils.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.
extern "C-unwind" {
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_realloc_frame_buffer")]
    fn aom_realloc_frame_buffer(
        ybf: *mut YV12_BUFFER_CONFIG,
        width: core::ffi::c_int,
        height: core::ffi::c_int,
        ss_x: core::ffi::c_int,
        ss_y: core::ffi::c_int,
        use_highbitdepth: core::ffi::c_int,
        border: core::ffi::c_int,
        byte_alignment: core::ffi::c_int,
        fb: *mut aom_codec_frame_buffer_t,
        cb: aom_get_frame_buffer_cb_fn_t,
        cb_priv: *mut core::ffi::c_void,
        alloc_pyramid: bool,
        alloc_y_plane_only: core::ffi::c_int,
    ) -> core::ffi::c_int;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_clearall_segfeatures")]
    fn av1_clearall_segfeatures(seg: *mut segmentation);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_enable_segfeature")]
    fn av1_enable_segfeature(
        seg: *mut segmentation,
        segment_id: core::ffi::c_int,
        feature_id: SEG_LVL_FEATURES,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_calculate_segdata")]
    fn av1_calculate_segdata(seg: *mut segmentation);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_set_segdata")]
    fn av1_set_segdata(
        seg: *mut segmentation,
        segment_id: core::ffi::c_int,
        feature_id: SEG_LVL_FEATURES,
        seg_data: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_calloc")]
    fn aom_calloc(num: size_t, size: size_t) -> *mut core::ffi::c_void;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_free")]
    fn aom_free(memblk: *mut core::ffi::c_void);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_setup_past_independence")]
    fn av1_setup_past_independence(cm: *mut AV1Common);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_resize_and_extend_frame_c")]
    fn av1_resize_and_extend_frame_c(
        src: *const YV12_BUFFER_CONFIG,
        dst: *mut YV12_BUFFER_CONFIG,
        filter: InterpFilter,
        phase: core::ffi::c_int,
        num_planes: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_internal_error")]
    fn aom_internal_error(
        info: *mut aom_internal_error_info,
        error: aom_codec_err_t,
        fmt: *const core::ffi::c_char,
        ...
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_film_grain_table_read")]
    fn aom_film_grain_table_read(
        table: *mut aom_film_grain_table_t,
        filename: *const core::ffi::c_char,
        error_info: *mut aom_internal_error_info,
    ) -> aom_codec_err_t;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_film_grain_table_free")]
    fn aom_film_grain_table_free(t: *mut aom_film_grain_table_t);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_encode_frame")]
    fn av1_encode_frame(cpi: *mut AV1_COMP);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_realloc_and_scale_if_required")]
    fn av1_realloc_and_scale_if_required(
        cm: *mut AV1_COMMON,
        unscaled: *mut YV12_BUFFER_CONFIG,
        scaled: *mut YV12_BUFFER_CONFIG,
        filter: InterpFilter,
        phase: core::ffi::c_int,
        use_optimized_scaler: bool,
        for_psnr: bool,
        border_in_pixels: core::ffi::c_int,
        alloc_pyramid: bool,
    ) -> *mut YV12_BUFFER_CONFIG;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_resize_and_extend_frame_nonnormative")]
    fn av1_resize_and_extend_frame_nonnormative(
        src: *const YV12_BUFFER_CONFIG,
        dst: *mut YV12_BUFFER_CONFIG,
        bd: core::ffi::c_int,
        num_planes: core::ffi::c_int,
    ) -> bool;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_hash_is_horizontal_perfect")]
    fn av1_hash_is_horizontal_perfect(
        picture: *const YV12_BUFFER_CONFIG,
        block_size: core::ffi::c_int,
        x_start: core::ffi::c_int,
        y_start: core::ffi::c_int,
    ) -> core::ffi::c_int;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_hash_is_vertical_perfect")]
    fn av1_hash_is_vertical_perfect(
        picture: *const YV12_BUFFER_CONFIG,
        block_size: core::ffi::c_int,
        x_start: core::ffi::c_int,
        y_start: core::ffi::c_int,
    ) -> core::ffi::c_int;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_rc_pick_q_and_bounds")]
    fn av1_rc_pick_q_and_bounds(
        cpi: *mut AV1_COMP,
        width: core::ffi::c_int,
        height: core::ffi::c_int,
        gf_index: core::ffi::c_int,
        bottom_index: *mut core::ffi::c_int,
        top_index: *mut core::ffi::c_int,
    ) -> core::ffi::c_int;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_compute_qdelta")]
    fn av1_compute_qdelta(
        rc: *const RATE_CONTROL,
        qstart: core::ffi::c_double,
        qtarget: core::ffi::c_double,
        bit_depth: aom_bit_depth_t,
    ) -> core::ffi::c_int;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_init_quantizer")]
    fn av1_init_quantizer(
        enc_quant_dequant_params: *mut EncQuantDequantParams,
        quant_params: *mut CommonQuantParams,
        bit_depth: aom_bit_depth_t,
        sharpness: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_set_quantizer")]
    fn av1_set_quantizer(
        cm: *mut AV1Common,
        min_qmlevel: core::ffi::c_int,
        max_qmlevel: core::ffi::c_int,
        q: core::ffi::c_int,
        enable_chroma_deltaq: core::ffi::c_int,
        enable_hdr_deltaq: core::ffi::c_int,
        is_allintra: bool,
        tuning: aom_tune_metric,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_quantizer_to_qindex")]
    fn av1_quantizer_to_qindex(quantizer: core::ffi::c_int) -> core::ffi::c_int;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_compute_rd_mult")]
    fn av1_compute_rd_mult(
        qindex: core::ffi::c_int,
        bit_depth: aom_bit_depth_t,
        update_type: FRAME_UPDATE_TYPE,
        layer_depth: core::ffi::c_int,
        boost_index: core::ffi::c_int,
        frame_type: FRAME_TYPE,
        use_fixed_qp_offsets: core::ffi::c_int,
        is_stat_consumption_stage_0: core::ffi::c_int,
        tuning: aom_tune_metric,
        mode: MODE,
    ) -> core::ffi::c_int;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_set_speed_features_framesize_dependent")]
    fn av1_set_speed_features_framesize_dependent(
        cpi: *mut AV1_COMP,
        speed: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_set_speed_features_qindex_dependent")]
    fn av1_set_speed_features_qindex_dependent(
        cpi: *mut AV1_COMP,
        speed: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_tpl_ptr_pos")]
    fn av1_tpl_ptr_pos(
        mi_row: core::ffi::c_int,
        mi_col: core::ffi::c_int,
        stride: core::ffi::c_int,
        right_shift: uint8_t,
    ) -> core::ffi::c_int;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_tpl_stats_ready")]
    fn av1_tpl_stats_ready(
        tpl_data: *const TplParams,
        gf_frame_index: core::ffi::c_int,
    ) -> core::ffi::c_int;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_tpl_rdmult_setup")]
    fn av1_tpl_rdmult_setup(cpi: *mut AV1_COMP);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_tpl_get_q_index")]
    fn av1_tpl_get_q_index(
        tpl_data: *const TplParams,
        gf_frame_index: core::ffi::c_int,
        leaf_qindex: core::ffi::c_int,
        bit_depth: aom_bit_depth_t,
    ) -> core::ffi::c_int;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_get_q_index_from_qstep_ratio")]
    fn av1_get_q_index_from_qstep_ratio(
        leaf_qindex: core::ffi::c_int,
        qstep_ratio: core::ffi::c_double,
        bit_depth: aom_bit_depth_t,
    ) -> core::ffi::c_int;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_get_perpixel_variance_facade")]
    fn av1_get_perpixel_variance_facade(
        cpi: *const AV1_COMP,
        xd: *const MACROBLOCKD,
        ref_0: *const buf_2d,
        bsize: BLOCK_SIZE,
        plane: core::ffi::c_int,
    ) -> core::ffi::c_uint;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_yv12_realloc_with_new_border_c")]
    fn aom_yv12_realloc_with_new_border_c(
        ybf: *mut yv12_buffer_config,
        new_border: core::ffi::c_int,
        byte_alignment: core::ffi::c_int,
        alloc_pyramid: bool,
        num_planes: core::ffi::c_int,
    ) -> core::ffi::c_int;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_gop_bit_allocation")]
    fn av1_gop_bit_allocation(
        cpi: *const AV1_COMP,
        rc: *mut RATE_CONTROL,
        gf_group: *mut GF_GROUP,
        is_key_frame: core::ffi::c_int,
        use_arf: core::ffi::c_int,
        gf_group_bits: int64_t,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_setup_target_rate")]
    fn av1_setup_target_rate(cpi: *mut AV1_COMP);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_calc_highbd_psnr")]
    fn aom_calc_highbd_psnr(
        a: *const YV12_BUFFER_CONFIG,
        b: *const YV12_BUFFER_CONFIG,
        psnr: *mut PSNR_STATS,
        bit_depth: core::ffi::c_uint,
        in_bit_depth: core::ffi::c_uint,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_enable_segmentation")]
    fn av1_enable_segmentation(seg: *mut segmentation);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_disable_segmentation")]
    fn av1_disable_segmentation(seg: *mut segmentation);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_disable_segfeature")]
    fn av1_disable_segfeature(
        seg: *mut segmentation,
        segment_id: core::ffi::c_int,
        feature_id: SEG_LVL_FEATURES,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_clear_segdata")]
    fn av1_clear_segdata(
        seg: *mut segmentation,
        segment_id: core::ffi::c_int,
        feature_id: SEG_LVL_FEATURES,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_set_variance_partition_thresholds")]
    fn av1_set_variance_partition_thresholds(
        cpi: *mut AV1_COMP,
        q: core::ffi::c_int,
        content_lowsumdiff: core::ffi::c_int,
    );
}
#[repr(C)]
pub struct AVxWorkerImpl([u8; 0], core::marker::PhantomData<(*mut u8, core::marker::PhantomPinned)>);
#[repr(C)]
pub struct aom_denoise_and_model_t([u8; 0], core::marker::PhantomData<(*mut u8, core::marker::PhantomPinned)>);
pub type size_t = usize;
pub type int8_t = i8;
pub type int16_t = i16;
pub type int32_t = i32;
pub type int64_t = i64;
pub type uint8_t = u8;
pub type uint16_t = u16;
pub type uint32_t = u32;
pub type uint64_t = u64;
pub type uintptr_t = usize;
pub type aom_color_primaries = core::ffi::c_uint;
pub const AOM_CICP_CP_RESERVED_23: aom_color_primaries = 23;
pub const AOM_CICP_CP_EBU_3213: aom_color_primaries = 22;
pub const AOM_CICP_CP_RESERVED_13: aom_color_primaries = 13;
pub const AOM_CICP_CP_SMPTE_432: aom_color_primaries = 12;
pub const AOM_CICP_CP_SMPTE_431: aom_color_primaries = 11;
pub const AOM_CICP_CP_XYZ: aom_color_primaries = 10;
pub const AOM_CICP_CP_BT_2020: aom_color_primaries = 9;
pub const AOM_CICP_CP_GENERIC_FILM: aom_color_primaries = 8;
pub const AOM_CICP_CP_SMPTE_240: aom_color_primaries = 7;
pub const AOM_CICP_CP_BT_601: aom_color_primaries = 6;
pub const AOM_CICP_CP_BT_470_B_G: aom_color_primaries = 5;
pub const AOM_CICP_CP_BT_470_M: aom_color_primaries = 4;
pub const AOM_CICP_CP_RESERVED_3: aom_color_primaries = 3;
pub const AOM_CICP_CP_UNSPECIFIED: aom_color_primaries = 2;
pub const AOM_CICP_CP_BT_709: aom_color_primaries = 1;
pub const AOM_CICP_CP_RESERVED_0: aom_color_primaries = 0;
pub type aom_color_primaries_t = aom_color_primaries;
pub type aom_transfer_characteristics = core::ffi::c_uint;
pub const AOM_CICP_TC_RESERVED_19: aom_transfer_characteristics = 19;
pub const AOM_CICP_TC_HLG: aom_transfer_characteristics = 18;
pub const AOM_CICP_TC_SMPTE_428: aom_transfer_characteristics = 17;
pub const AOM_CICP_TC_SMPTE_2084: aom_transfer_characteristics = 16;
pub const AOM_CICP_TC_BT_2020_12_BIT: aom_transfer_characteristics = 15;
pub const AOM_CICP_TC_BT_2020_10_BIT: aom_transfer_characteristics = 14;
pub const AOM_CICP_TC_SRGB: aom_transfer_characteristics = 13;
pub const AOM_CICP_TC_BT_1361: aom_transfer_characteristics = 12;
pub const AOM_CICP_TC_IEC_61966: aom_transfer_characteristics = 11;
pub const AOM_CICP_TC_LOG_100_SQRT10: aom_transfer_characteristics = 10;
pub const AOM_CICP_TC_LOG_100: aom_transfer_characteristics = 9;
pub const AOM_CICP_TC_LINEAR: aom_transfer_characteristics = 8;
pub const AOM_CICP_TC_SMPTE_240: aom_transfer_characteristics = 7;
pub const AOM_CICP_TC_BT_601: aom_transfer_characteristics = 6;
pub const AOM_CICP_TC_BT_470_B_G: aom_transfer_characteristics = 5;
pub const AOM_CICP_TC_BT_470_M: aom_transfer_characteristics = 4;
pub const AOM_CICP_TC_RESERVED_3: aom_transfer_characteristics = 3;
pub const AOM_CICP_TC_UNSPECIFIED: aom_transfer_characteristics = 2;
pub const AOM_CICP_TC_BT_709: aom_transfer_characteristics = 1;
pub const AOM_CICP_TC_RESERVED_0: aom_transfer_characteristics = 0;
pub type aom_transfer_characteristics_t = aom_transfer_characteristics;
pub type aom_matrix_coefficients = core::ffi::c_uint;
pub const AOM_CICP_MC_YCGCO_RO: aom_matrix_coefficients = 17;
pub const AOM_CICP_MC_YCGCO_RE: aom_matrix_coefficients = 16;
pub const AOM_CICP_MC_IPT_C2: aom_matrix_coefficients = 15;
pub const AOM_CICP_MC_RESERVED_15: aom_matrix_coefficients = 15;
pub const AOM_CICP_MC_ICTCP: aom_matrix_coefficients = 14;
pub const AOM_CICP_MC_CHROMAT_CL: aom_matrix_coefficients = 13;
pub const AOM_CICP_MC_CHROMAT_NCL: aom_matrix_coefficients = 12;
pub const AOM_CICP_MC_SMPTE_2085: aom_matrix_coefficients = 11;
pub const AOM_CICP_MC_BT_2020_CL: aom_matrix_coefficients = 10;
pub const AOM_CICP_MC_BT_2020_NCL: aom_matrix_coefficients = 9;
pub const AOM_CICP_MC_SMPTE_YCGCO: aom_matrix_coefficients = 8;
pub const AOM_CICP_MC_SMPTE_240: aom_matrix_coefficients = 7;
pub const AOM_CICP_MC_BT_601: aom_matrix_coefficients = 6;
pub const AOM_CICP_MC_BT_470_B_G: aom_matrix_coefficients = 5;
pub const AOM_CICP_MC_FCC: aom_matrix_coefficients = 4;
pub const AOM_CICP_MC_RESERVED_3: aom_matrix_coefficients = 3;
pub const AOM_CICP_MC_UNSPECIFIED: aom_matrix_coefficients = 2;
pub const AOM_CICP_MC_BT_709: aom_matrix_coefficients = 1;
pub const AOM_CICP_MC_IDENTITY: aom_matrix_coefficients = 0;
pub type aom_matrix_coefficients_t = aom_matrix_coefficients;
pub type aom_color_range = core::ffi::c_uint;
pub const AOM_CR_FULL_RANGE: aom_color_range = 1;
pub const AOM_CR_STUDIO_RANGE: aom_color_range = 0;
pub type aom_color_range_t = aom_color_range;
pub type aom_chroma_sample_position = core::ffi::c_uint;
pub const AOM_CSP_RESERVED: aom_chroma_sample_position = 3;
pub const AOM_CSP_COLOCATED: aom_chroma_sample_position = 2;
pub const AOM_CSP_VERTICAL: aom_chroma_sample_position = 1;
pub const AOM_CSP_UNKNOWN: aom_chroma_sample_position = 0;
pub type aom_chroma_sample_position_t = aom_chroma_sample_position;
pub type aom_metadata_insert_flags = core::ffi::c_uint;
pub const AOM_MIF_ANY_FRAME_LAYER_SPECIFIC: aom_metadata_insert_flags = 18;
pub const AOM_MIF_KEY_FRAME_LAYER_SPECIFIC: aom_metadata_insert_flags = 17;
pub const AOM_MIF_NON_KEY_FRAME_LAYER_SPECIFIC: aom_metadata_insert_flags = 16;
pub const AOM_MIF_ANY_FRAME: aom_metadata_insert_flags = 2;
pub const AOM_MIF_KEY_FRAME: aom_metadata_insert_flags = 1;
pub const AOM_MIF_NON_KEY_FRAME: aom_metadata_insert_flags = 0;
pub type aom_metadata_insert_flags_t = aom_metadata_insert_flags;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_metadata_array {
    pub sz: size_t,
    pub metadata_array: *mut *mut aom_metadata_t,
}
pub type aom_metadata_t = aom_metadata;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_metadata {
    pub type_0: uint32_t,
    pub payload: *mut uint8_t,
    pub sz: size_t,
    pub insert_flag: aom_metadata_insert_flags_t,
}
pub type aom_metadata_array_t = aom_metadata_array;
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
pub type aom_codec_pts_t = int64_t;
pub type aom_fixed_buf_t = aom_fixed_buf;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_fixed_buf {
    pub buf: *mut core::ffi::c_void,
    pub sz: size_t,
}
pub type aom_rc_mode = core::ffi::c_uint;
pub const AOM_Q: aom_rc_mode = 3;
pub const AOM_CQ: aom_rc_mode = 2;
pub const AOM_CBR: aom_rc_mode = 1;
pub const AOM_VBR: aom_rc_mode = 0;
pub type aom_superres_mode = core::ffi::c_uint;
pub const AOM_SUPERRES_AUTO: aom_superres_mode = 4;
pub const AOM_SUPERRES_QTHRESH: aom_superres_mode = 3;
pub const AOM_SUPERRES_RANDOM: aom_superres_mode = 2;
pub const AOM_SUPERRES_FIXED: aom_superres_mode = 1;
pub const AOM_SUPERRES_NONE: aom_superres_mode = 0;
pub type aom_enc_pass = core::ffi::c_uint;
pub const AOM_RC_LAST_PASS: aom_enc_pass = 2;
pub const AOM_RC_THIRD_PASS: aom_enc_pass = 3;
pub const AOM_RC_SECOND_PASS: aom_enc_pass = 2;
pub const AOM_RC_FIRST_PASS: aom_enc_pass = 1;
pub const AOM_RC_ONE_PASS: aom_enc_pass = 0;
pub type aom_bit_depth_t = aom_bit_depth;
pub type aom_bit_depth = core::ffi::c_uint;
pub const AOM_BITS_12: aom_bit_depth = 12;
pub const AOM_BITS_10: aom_bit_depth = 10;
pub const AOM_BITS_8: aom_bit_depth = 8;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_codec_cx_pkt {
    pub kind: aom_codec_cx_pkt_kind,
    pub data: C2RustUnnamed,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub union C2RustUnnamed {
    pub frame: C2RustUnnamed_0,
    pub twopass_stats: aom_fixed_buf_t,
    pub firstpass_mb_stats: aom_fixed_buf_t,
    pub psnr: aom_psnr_pkt,
    pub raw: aom_fixed_buf_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_psnr_pkt {
    pub samples: [core::ffi::c_uint; 4],
    pub sse: [uint64_t; 4],
    pub psnr: [core::ffi::c_double; 4],
    pub samples_hbd: [core::ffi::c_uint; 4],
    pub sse_hbd: [uint64_t; 4],
    pub psnr_hbd: [core::ffi::c_double; 4],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_0 {
    pub buf: *mut core::ffi::c_void,
    pub sz: size_t,
    pub pts: aom_codec_pts_t,
    pub duration: core::ffi::c_ulong,
    pub flags: aom_codec_frame_flags_t,
    pub partition_id: core::ffi::c_int,
    pub vis_frame_size: size_t,
}
pub type aom_codec_frame_flags_t = uint32_t;
pub type aom_codec_cx_pkt_kind = core::ffi::c_uint;
pub const AOM_CODEC_CUSTOM_PKT: aom_codec_cx_pkt_kind = 256;
pub const AOM_CODEC_PSNR_PKT: aom_codec_cx_pkt_kind = 3;
pub const AOM_CODEC_FPMB_STATS_PKT: aom_codec_cx_pkt_kind = 2;
pub const AOM_CODEC_STATS_PKT: aom_codec_cx_pkt_kind = 1;
pub const AOM_CODEC_CX_FRAME_PKT: aom_codec_cx_pkt_kind = 0;
pub type aom_enc_frame_flags_t = core::ffi::c_long;
pub type aom_release_frame_buffer_cb_fn_t = Option<
    unsafe extern "C-unwind" fn(
        *mut core::ffi::c_void,
        *mut aom_codec_frame_buffer_t,
    ) -> core::ffi::c_int,
>;
pub type aom_codec_frame_buffer_t = aom_codec_frame_buffer;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_codec_frame_buffer {
    pub data: *mut uint8_t,
    pub size: size_t,
    pub priv_0: *mut core::ffi::c_void,
}
pub type aom_get_frame_buffer_cb_fn_t = Option<
    unsafe extern "C-unwind" fn(
        *mut core::ffi::c_void,
        size_t,
        *mut aom_codec_frame_buffer_t,
    ) -> core::ffi::c_int,
>;
pub type aom_superblock_size = core::ffi::c_uint;
pub const AOM_SUPERBLOCK_SIZE_DYNAMIC: aom_superblock_size = 2;
pub const AOM_SUPERBLOCK_SIZE_128X128: aom_superblock_size = 1;
pub const AOM_SUPERBLOCK_SIZE_64X64: aom_superblock_size = 0;
pub type aom_superblock_size_t = aom_superblock_size;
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
pub struct aom_fullpel_mv {
    pub row: int16_t,
    pub col: int16_t,
}
pub type AOM_FULLPEL_MV = aom_fullpel_mv;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_mv {
    pub row: int16_t,
    pub col: int16_t,
}
pub type AOM_MV = aom_mv;
#[derive(Copy, Clone)]
#[repr(C)]
pub union aom_int_mv {
    pub as_int: uint32_t,
    pub as_mv: AOM_MV,
    pub as_fullmv: AOM_FULLPEL_MV,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AomTplBlockStats {
    pub row: int16_t,
    pub col: int16_t,
    pub srcrf_sse: int64_t,
    pub srcrf_dist: int64_t,
    pub recrf_sse: int64_t,
    pub recrf_dist: int64_t,
    pub intra_sse: int64_t,
    pub intra_dist: int64_t,
    pub cmp_recrf_dist: [int64_t; 2],
    pub mc_dep_rate: int64_t,
    pub mc_dep_dist: int64_t,
    pub pred_error: [int64_t; 7],
    pub intra_cost: int32_t,
    pub inter_cost: int32_t,
    pub srcrf_rate: int32_t,
    pub recrf_rate: int32_t,
    pub intra_rate: int32_t,
    pub cmp_recrf_rate: [int32_t; 2],
    pub mv: [aom_int_mv; 7],
    pub ref_frame_index: [int8_t; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AomTplFrameStats {
    pub frame_width: core::ffi::c_int,
    pub frame_height: core::ffi::c_int,
    pub num_blocks: core::ffi::c_int,
    pub block_stats_list: *mut AomTplBlockStats,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AomTplGopStats {
    pub size: core::ffi::c_int,
    pub frame_stats_list: *mut AomTplFrameStats,
}
pub type aom_rc_type = core::ffi::c_uint;
pub const AOM_RC_GOP_QP_RDMULT: aom_rc_type = 7;
pub const AOM_RC_GOP_QP: aom_rc_type = 3;
pub const AOM_RC_RDMULT: aom_rc_type = 4;
pub const AOM_RC_GOP: aom_rc_type = 2;
pub const AOM_RC_QP: aom_rc_type = 1;
pub const AOM_RC_NONE: aom_rc_type = 0;
pub type aom_rc_type_t = aom_rc_type;
pub type aom_ext_rc_mode = core::ffi::c_uint;
pub const AOM_RC_CQ: aom_ext_rc_mode = 2;
pub const AOM_RC_VBR: aom_ext_rc_mode = 1;
pub const AOM_RC_QMODE: aom_ext_rc_mode = 0;
pub type aom_ext_rc_mode_t = aom_ext_rc_mode;
pub type aom_rc_frame_update_type = core::ffi::c_int;
pub const AOM_RC_INTNL_ARF_UPDATE: aom_rc_frame_update_type = 6;
pub const AOM_RC_INTNL_OVERLAY_UPDATE: aom_rc_frame_update_type = 5;
pub const AOM_RC_OVERLAY_UPDATE: aom_rc_frame_update_type = 4;
pub const AOM_RC_ARF_UPDATE: aom_rc_frame_update_type = 3;
pub const AOM_RC_GF_UPDATE: aom_rc_frame_update_type = 2;
pub const AOM_RC_LF_UPDATE: aom_rc_frame_update_type = 1;
pub const AOM_RC_KF_UPDATE: aom_rc_frame_update_type = 0;
pub const AOM_RC_INVALID_UPDATE_TYPE: aom_rc_frame_update_type = -1;
pub type aom_rc_frame_update_type_t = aom_rc_frame_update_type;
pub type aom_rc_ref_name = core::ffi::c_int;
pub const AOM_RC_ALTREF_FRAME: aom_rc_ref_name = 7;
pub const AOM_RC_ALTREF2_FRAME: aom_rc_ref_name = 6;
pub const AOM_RC_BWDREF_FRAME: aom_rc_ref_name = 5;
pub const AOM_RC_GOLDEN_FRAME: aom_rc_ref_name = 4;
pub const AOM_RC_LAST3_FRAME: aom_rc_ref_name = 3;
pub const AOM_RC_LAST2_FRAME: aom_rc_ref_name = 2;
pub const AOM_RC_LAST_FRAME: aom_rc_ref_name = 1;
pub const AOM_RC_INTRA_FRAME: aom_rc_ref_name = 0;
pub const AOM_RC_INVALID_REF_FRAME: aom_rc_ref_name = -1;
pub type aom_rc_ref_name_t = aom_rc_ref_name;
pub type aom_rc_model_t = *mut core::ffi::c_void;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_sb_parameters {
    pub q_index: core::ffi::c_int,
    pub rdmult: core::ffi::c_int,
}
pub type aom_sb_params = aom_sb_parameters;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_rc_encodeframe_decision {
    pub q_index: core::ffi::c_int,
    pub rdmult: core::ffi::c_int,
    pub use_delta_q: *mut core::ffi::c_int,
    pub sb_params_list: *mut aom_sb_params,
}
pub type aom_rc_encodeframe_decision_t = aom_rc_encodeframe_decision;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_rc_encodeframe_info {
    pub frame_type: core::ffi::c_int,
    pub show_index: core::ffi::c_int,
    pub coding_index: core::ffi::c_int,
    pub gop_index: core::ffi::c_int,
    pub ref_frame_coding_indexes: [core::ffi::c_int; 8],
    pub ref_frame_valid_list: [core::ffi::c_int; 8],
    pub gop_size: core::ffi::c_int,
    pub use_alt_ref: core::ffi::c_int,
}
pub type aom_rc_encodeframe_info_t = aom_rc_encodeframe_info;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_rc_encodeframe_result {
    pub bit_count: int64_t,
    pub actual_encoding_qindex: core::ffi::c_int,
}
pub type aom_rc_encodeframe_result_t = aom_rc_encodeframe_result;
pub type aom_rc_status = core::ffi::c_uint;
pub const AOM_RC_ERROR: aom_rc_status = 1;
pub const AOM_RC_OK: aom_rc_status = 0;
pub type aom_rc_status_t = aom_rc_status;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_rc_frame_stats {
    pub frame: core::ffi::c_double,
    pub weight: core::ffi::c_double,
    pub intra_error: core::ffi::c_double,
    pub frame_avg_wavelet_energy: core::ffi::c_double,
    pub coded_error: core::ffi::c_double,
    pub sr_coded_error: core::ffi::c_double,
    pub pcnt_inter: core::ffi::c_double,
    pub pcnt_motion: core::ffi::c_double,
    pub pcnt_second_ref: core::ffi::c_double,
    pub pcnt_neutral: core::ffi::c_double,
    pub intra_skip_pct: core::ffi::c_double,
    pub inactive_zone_rows: core::ffi::c_double,
    pub inactive_zone_cols: core::ffi::c_double,
    pub MVr: core::ffi::c_double,
    pub mvr_abs: core::ffi::c_double,
    pub MVc: core::ffi::c_double,
    pub mvc_abs: core::ffi::c_double,
    pub MVrv: core::ffi::c_double,
    pub MVcv: core::ffi::c_double,
    pub mv_in_out_count: core::ffi::c_double,
    pub new_mv_count: core::ffi::c_double,
    pub duration: core::ffi::c_double,
    pub count: core::ffi::c_double,
    pub raw_error_stdev: core::ffi::c_double,
    pub is_flash: int64_t,
    pub noise_var: core::ffi::c_double,
    pub cor_coeff: core::ffi::c_double,
    pub log_intra_error: core::ffi::c_double,
    pub log_coded_error: core::ffi::c_double,
}
pub type aom_rc_frame_stats_t = aom_rc_frame_stats;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_rc_firstpass_stats {
    pub frame_stats: *mut aom_rc_frame_stats_t,
    pub num_frames: core::ffi::c_int,
}
pub type aom_rc_firstpass_stats_t = aom_rc_firstpass_stats;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_rc_config {
    pub frame_width: core::ffi::c_int,
    pub frame_height: core::ffi::c_int,
    pub show_frame_count: core::ffi::c_int,
    pub max_gf_interval: core::ffi::c_int,
    pub min_gf_interval: core::ffi::c_int,
    pub target_bitrate_kbps: core::ffi::c_int,
    pub frame_rate_num: core::ffi::c_int,
    pub frame_rate_den: core::ffi::c_int,
    pub rc_mode: aom_ext_rc_mode_t,
    pub overshoot_percent: core::ffi::c_int,
    pub undershoot_percent: core::ffi::c_int,
    pub min_base_q_index: core::ffi::c_int,
    pub max_base_q_index: core::ffi::c_int,
    pub base_qp: core::ffi::c_int,
    pub superblock_size: core::ffi::c_int,
}
pub type aom_rc_config_t = aom_rc_config;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_rc_ref_frame {
    pub index: [core::ffi::c_int; 8],
    pub name: [aom_rc_ref_name_t; 8],
}
pub type aom_rc_ref_frame_t = aom_rc_ref_frame;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_rc_single_ref_frame {
    pub index: core::ffi::c_int,
    pub name: aom_rc_ref_name_t,
}
pub type aom_rc_single_ref_frame_t = aom_rc_single_ref_frame;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_rc_gop_frame {
    pub order_idx: core::ffi::c_int,
    pub coding_idx: core::ffi::c_int,
    pub display_idx: core::ffi::c_int,
    pub order_hint: core::ffi::c_int,
    pub global_order_idx: core::ffi::c_int,
    pub global_coding_idx: core::ffi::c_int,
    pub is_key_frame: core::ffi::c_int,
    pub update_type: aom_rc_frame_update_type_t,
    pub colocated_ref_idx: core::ffi::c_int,
    pub update_ref_idx: core::ffi::c_int,
    pub extra_refresh_frame_flags: core::ffi::c_int,
    pub ref_frame_list: aom_rc_ref_frame_t,
    pub layer_depth: core::ffi::c_int,
    pub primary_ref_frame: aom_rc_single_ref_frame_t,
}
pub type aom_rc_gop_frame_t = aom_rc_gop_frame;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_rc_gop_decision {
    pub show_frame_count: core::ffi::c_int,
    pub order_hint_offset: core::ffi::c_int,
    pub global_order_idx_offset: core::ffi::c_int,
    pub global_coding_idx_offset: core::ffi::c_int,
    pub is_scene_cut: core::ffi::c_int,
    pub base_q_ratio: core::ffi::c_double,
    pub gop_frame_list: *mut aom_rc_gop_frame_t,
    pub gop_frame_count: core::ffi::c_int,
}
pub type aom_rc_gop_decision_t = aom_rc_gop_decision;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_rc_key_frame_decision {
    pub key_frame_show_index: core::ffi::c_int,
    pub key_frame_group_size: core::ffi::c_int,
}
pub type aom_rc_key_frame_decision_t = aom_rc_key_frame_decision;
pub type aom_rc_create_model_cb_fn_t = Option<
    unsafe extern "C-unwind" fn(
        *mut core::ffi::c_void,
        *const aom_rc_config_t,
        *mut aom_rc_model_t,
    ) -> aom_rc_status_t,
>;
pub type aom_rc_send_firstpass_stats_cb_fn_t = Option<
    unsafe extern "C-unwind" fn(
        aom_rc_model_t,
        *const aom_rc_firstpass_stats_t,
    ) -> aom_rc_status_t,
>;
pub type aom_rc_send_tpl_gop_stats_cb_fn_t = Option<
    unsafe extern "C-unwind" fn(aom_rc_model_t, *const AomTplGopStats) -> aom_rc_status_t,
>;
pub type aom_rc_get_encodeframe_decision_cb_fn_t = Option<
    unsafe extern "C-unwind" fn(
        aom_rc_model_t,
        core::ffi::c_int,
        *mut aom_rc_encodeframe_decision_t,
    ) -> aom_rc_status_t,
>;
pub type aom_rc_update_encodeframe_result_cb_fn_t = Option<
    unsafe extern "C-unwind" fn(
        aom_rc_model_t,
        *const aom_rc_encodeframe_result_t,
    ) -> aom_rc_status_t,
>;
pub type aom_rc_get_key_frame_decision_cb_fn_t = Option<
    unsafe extern "C-unwind" fn(
        aom_rc_model_t,
        *mut aom_rc_key_frame_decision_t,
    ) -> aom_rc_status_t,
>;
pub type aom_rc_get_gop_decision_cb_fn_t = Option<
    unsafe extern "C-unwind" fn(aom_rc_model_t, *mut aom_rc_gop_decision_t) -> aom_rc_status_t,
>;
pub type aom_rc_get_frame_rdmult_cb_fn_t = Option<
    unsafe extern "C-unwind" fn(
        aom_rc_model_t,
        *const aom_rc_encodeframe_info_t,
        *mut core::ffi::c_int,
    ) -> aom_rc_status_t,
>;
pub type aom_rc_delete_model_cb_fn_t = Option<
    unsafe extern "C-unwind" fn(aom_rc_model_t) -> aom_rc_status_t,
>;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_rc_funcs {
    pub rc_type: aom_rc_type_t,
    pub create_model: aom_rc_create_model_cb_fn_t,
    pub send_firstpass_stats: aom_rc_send_firstpass_stats_cb_fn_t,
    pub send_tpl_gop_stats: aom_rc_send_tpl_gop_stats_cb_fn_t,
    pub get_encodeframe_decision: aom_rc_get_encodeframe_decision_cb_fn_t,
    pub update_encodeframe_result: aom_rc_update_encodeframe_result_cb_fn_t,
    pub get_key_frame_decision: aom_rc_get_key_frame_decision_cb_fn_t,
    pub get_gop_decision: aom_rc_get_gop_decision_cb_fn_t,
    pub get_frame_rdmult: aom_rc_get_frame_rdmult_cb_fn_t,
    pub delete_model: aom_rc_delete_model_cb_fn_t,
    pub priv_0: *mut core::ffi::c_void,
}
pub type aom_rc_funcs_t = aom_rc_funcs;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_roi_map {
    pub enabled: uint8_t,
    pub roi_map: *mut core::ffi::c_uchar,
    pub rows: core::ffi::c_uint,
    pub cols: core::ffi::c_uint,
    pub delta_q: [core::ffi::c_int; 8],
    pub delta_lf: [core::ffi::c_int; 8],
    pub skip: [core::ffi::c_int; 8],
    pub ref_frame: [core::ffi::c_int; 8],
    pub delta_qp_enabled: core::ffi::c_int,
    pub reference_enabled: core::ffi::c_int,
    pub rdmult_delta_qp: core::ffi::c_int,
}
pub type aom_roi_map_t = aom_roi_map;
pub type aom_tune_content = core::ffi::c_uint;
pub const AOM_CONTENT_INVALID: aom_tune_content = 3;
pub const AOM_CONTENT_FILM: aom_tune_content = 2;
pub const AOM_CONTENT_SCREEN: aom_tune_content = 1;
pub const AOM_CONTENT_DEFAULT: aom_tune_content = 0;
pub type aom_screen_detection_mode = core::ffi::c_uint;
pub const AOM_SCREEN_DETECTION_ANTIALIASING_AWARE: aom_screen_detection_mode = 2;
pub const AOM_SCREEN_DETECTION_STANDARD: aom_screen_detection_mode = 1;
pub type aom_tune_metric = core::ffi::c_uint;
pub const AOM_TUNE_SSIMULACRA2: aom_tune_metric = 11;
pub const AOM_TUNE_IQ: aom_tune_metric = 10;
pub const AOM_TUNE_VMAF_SALIENCY_MAP: aom_tune_metric = 9;
pub const AOM_TUNE_BUTTERAUGLI: aom_tune_metric = 8;
pub const AOM_TUNE_VMAF_NEG_MAX_GAIN: aom_tune_metric = 7;
pub const AOM_TUNE_VMAF_MAX_GAIN: aom_tune_metric = 6;
pub const AOM_TUNE_VMAF_WITHOUT_PREPROCESSING: aom_tune_metric = 5;
pub const AOM_TUNE_VMAF_WITH_PREPROCESSING: aom_tune_metric = 4;
pub const AOM_TUNE_SSIM: aom_tune_metric = 1;
pub const AOM_TUNE_PSNR: aom_tune_metric = 0;
pub type aom_dist_metric = core::ffi::c_uint;
pub const AOM_DIST_METRIC_QM_PSNR: aom_dist_metric = 1;
pub const AOM_DIST_METRIC_PSNR: aom_dist_metric = 0;
pub type AOM_SVC_FRAME_DROP_MODE = core::ffi::c_uint;
pub const AOM_FULL_SUPERFRAME_DROP: AOM_SVC_FRAME_DROP_MODE = 1;
pub const AOM_LAYER_DROP: AOM_SVC_FRAME_DROP_MODE = 0;
pub type qm_val_t = uint8_t;
pub type tran_low_t = int32_t;
pub type TX_SIZE = uint8_t;
pub type TX_TYPE = uint8_t;
pub type float_t = core::ffi::c_float;
pub type FILE = libc::FILE;
pub type BITSTREAM_PROFILE = int8_t;
pub type BLOCK_SIZE = core::ffi::c_uchar;
pub const BLOCK_LARGEST: BLOCK_SIZE = 15;
pub const BLOCK_INVALID: BLOCK_SIZE = 255;
pub const BLOCK_SIZES: BLOCK_SIZE = 16;
pub const BLOCK_SIZES_ALL: BLOCK_SIZE = 22;
pub const BLOCK_64X16: BLOCK_SIZE = 21;
pub const BLOCK_16X64: BLOCK_SIZE = 20;
pub const BLOCK_32X8: BLOCK_SIZE = 19;
pub const BLOCK_8X32: BLOCK_SIZE = 18;
pub const BLOCK_16X4: BLOCK_SIZE = 17;
pub const BLOCK_4X16: BLOCK_SIZE = 16;
pub const BLOCK_128X128: BLOCK_SIZE = 15;
pub const BLOCK_128X64: BLOCK_SIZE = 14;
pub const BLOCK_64X128: BLOCK_SIZE = 13;
pub const BLOCK_64X64: BLOCK_SIZE = 12;
pub const BLOCK_64X32: BLOCK_SIZE = 11;
pub const BLOCK_32X64: BLOCK_SIZE = 10;
pub const BLOCK_32X32: BLOCK_SIZE = 9;
pub const BLOCK_32X16: BLOCK_SIZE = 8;
pub const BLOCK_16X32: BLOCK_SIZE = 7;
pub const BLOCK_16X16: BLOCK_SIZE = 6;
pub const BLOCK_16X8: BLOCK_SIZE = 5;
pub const BLOCK_8X16: BLOCK_SIZE = 4;
pub const BLOCK_8X8: BLOCK_SIZE = 3;
pub const BLOCK_8X4: BLOCK_SIZE = 2;
pub const BLOCK_4X8: BLOCK_SIZE = 1;
pub const BLOCK_4X4: BLOCK_SIZE = 0;
pub type PARTITION_TYPE = uint8_t;
pub type PARTITION_CONTEXT = core::ffi::c_char;
pub type TX_MODE = uint8_t;
pub type DUAL_FILTER_TYPE = uint8_t;
pub type C2RustUnnamed_1 = core::ffi::c_uint;
pub const AOM_REFFRAME_ALL: C2RustUnnamed_1 = 127;
pub const AOM_ALT_FLAG: C2RustUnnamed_1 = 64;
pub const AOM_ALT2_FLAG: C2RustUnnamed_1 = 32;
pub const AOM_BWD_FLAG: C2RustUnnamed_1 = 16;
pub const AOM_GOLD_FLAG: C2RustUnnamed_1 = 8;
pub const AOM_LAST3_FLAG: C2RustUnnamed_1 = 4;
pub const AOM_LAST2_FLAG: C2RustUnnamed_1 = 2;
pub const AOM_LAST_FLAG: C2RustUnnamed_1 = 1;
pub type PLANE_TYPE = uint8_t;
pub type PREDICTION_MODE = uint8_t;
pub type UV_PREDICTION_MODE = uint8_t;
pub type MOTION_MODE = uint8_t;
pub type INTERINTRA_MODE = uint8_t;
pub type COMPOUND_TYPE = uint8_t;
pub type FILTER_INTRA_MODE = uint8_t;
pub type AV1_LEVEL = uint8_t;
pub type TXFM_CONTEXT = uint8_t;
pub type C2RustUnnamed_2 = core::ffi::c_int;
pub const SINGLE_REFS: C2RustUnnamed_2 = 7;
pub const BWD_REFS: C2RustUnnamed_2 = 3;
pub const FWD_REFS: C2RustUnnamed_2 = 4;
pub const INTER_REFS_PER_FRAME: C2RustUnnamed_2 = 7;
pub const EXTREF_FRAME: C2RustUnnamed_2 = 8;
pub const REF_FRAMES: C2RustUnnamed_2 = 8;
pub const ALTREF_FRAME: C2RustUnnamed_2 = 7;
pub const ALTREF2_FRAME: C2RustUnnamed_2 = 6;
pub const BWDREF_FRAME: C2RustUnnamed_2 = 5;
pub const GOLDEN_FRAME: C2RustUnnamed_2 = 4;
pub const LAST3_FRAME: C2RustUnnamed_2 = 3;
pub const LAST2_FRAME: C2RustUnnamed_2 = 2;
pub const LAST_FRAME: C2RustUnnamed_2 = 1;
pub const INTRA_FRAME: C2RustUnnamed_2 = 0;
pub const NONE_FRAME: C2RustUnnamed_2 = -1;
pub type MV_REFERENCE_FRAME = int8_t;
pub type RestorationType = core::ffi::c_uint;
pub const RESTORE_TYPES: RestorationType = 4;
pub const RESTORE_SWITCHABLE_TYPES: RestorationType = 3;
pub const RESTORE_SWITCHABLE: RestorationType = 3;
pub const RESTORE_SGRPROJ: RestorationType = 2;
pub const RESTORE_WIENER: RestorationType = 1;
pub const RESTORE_NONE: RestorationType = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct image_pyramid {
    pub mutex: pthread_mutex_t,
    pub max_levels: core::ffi::c_int,
    pub filled_levels: core::ffi::c_int,
    pub buffer_alloc: *mut uint8_t,
    pub layers: *mut PyramidLayer,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct PyramidLayer {
    pub buffer: *mut uint8_t,
    pub width: core::ffi::c_int,
    pub height: core::ffi::c_int,
    pub stride: core::ffi::c_int,
}
pub type pthread_mutex_t = libc::pthread_mutex_t;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct corner_list {
    pub mutex: pthread_mutex_t,
    pub valid: bool,
    pub num_corners: core::ffi::c_int,
    pub corners: [core::ffi::c_int; 8192],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct yv12_buffer_config {
    pub c2rust_unnamed: C2RustUnnamed_13,
    pub c2rust_unnamed_0: C2RustUnnamed_11,
    pub c2rust_unnamed_1: C2RustUnnamed_9,
    pub c2rust_unnamed_2: C2RustUnnamed_7,
    pub c2rust_unnamed_3: C2RustUnnamed_5,
    pub c2rust_unnamed_4: C2RustUnnamed_3,
    pub use_external_reference_buffers: core::ffi::c_int,
    pub store_buf_adr: [*mut uint8_t; 3],
    pub y_pyramid: *mut image_pyramid,
    pub corners: *mut corner_list,
    pub buffer_alloc: *mut uint8_t,
    pub buffer_alloc_sz: size_t,
    pub border: core::ffi::c_int,
    pub frame_size: size_t,
    pub subsampling_x: core::ffi::c_int,
    pub subsampling_y: core::ffi::c_int,
    pub bit_depth: core::ffi::c_uint,
    pub color_primaries: aom_color_primaries_t,
    pub transfer_characteristics: aom_transfer_characteristics_t,
    pub matrix_coefficients: aom_matrix_coefficients_t,
    pub monochrome: uint8_t,
    pub chroma_sample_position: aom_chroma_sample_position_t,
    pub color_range: aom_color_range_t,
    pub render_width: core::ffi::c_int,
    pub render_height: core::ffi::c_int,
    pub corrupted: core::ffi::c_int,
    pub flags: core::ffi::c_int,
    pub metadata: *mut aom_metadata_array_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub union C2RustUnnamed_3 {
    pub c2rust_unnamed: C2RustUnnamed_4,
    pub buffers: [*mut uint8_t; 3],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_4 {
    pub y_buffer: *mut uint8_t,
    pub u_buffer: *mut uint8_t,
    pub v_buffer: *mut uint8_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub union C2RustUnnamed_5 {
    pub c2rust_unnamed: C2RustUnnamed_6,
    pub strides: [core::ffi::c_int; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_6 {
    pub y_stride: core::ffi::c_int,
    pub uv_stride: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub union C2RustUnnamed_7 {
    pub c2rust_unnamed: C2RustUnnamed_8,
    pub crop_heights: [core::ffi::c_int; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_8 {
    pub y_crop_height: core::ffi::c_int,
    pub uv_crop_height: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub union C2RustUnnamed_9 {
    pub c2rust_unnamed: C2RustUnnamed_10,
    pub crop_widths: [core::ffi::c_int; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_10 {
    pub y_crop_width: core::ffi::c_int,
    pub uv_crop_width: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub union C2RustUnnamed_11 {
    pub c2rust_unnamed: C2RustUnnamed_12,
    pub heights: [core::ffi::c_int; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_12 {
    pub y_height: core::ffi::c_int,
    pub uv_height: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub union C2RustUnnamed_13 {
    pub c2rust_unnamed: C2RustUnnamed_14,
    pub widths: [core::ffi::c_int; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_14 {
    pub y_width: core::ffi::c_int,
    pub uv_width: core::ffi::c_int,
}
pub type YV12_BUFFER_CONFIG = yv12_buffer_config;
pub type aom_cdf_prob = uint16_t;
pub type C2RustUnnamed_15 = core::ffi::c_uint;
pub const SEG_LVL_MAX: C2RustUnnamed_15 = 8;
pub const SEG_LVL_GLOBALMV: C2RustUnnamed_15 = 7;
pub const SEG_LVL_SKIP: C2RustUnnamed_15 = 6;
pub const SEG_LVL_REF_FRAME: C2RustUnnamed_15 = 5;
pub const SEG_LVL_ALT_LF_V: C2RustUnnamed_15 = 4;
pub const SEG_LVL_ALT_LF_U: C2RustUnnamed_15 = 3;
pub const SEG_LVL_ALT_LF_Y_H: C2RustUnnamed_15 = 2;
pub const SEG_LVL_ALT_LF_Y_V: C2RustUnnamed_15 = 1;
pub const SEG_LVL_ALT_Q: C2RustUnnamed_15 = 0;
pub type SEG_LVL_FEATURES = uint8_t;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct segmentation {
    pub enabled: uint8_t,
    pub update_map: uint8_t,
    pub update_data: uint8_t,
    pub temporal_update: uint8_t,
    pub feature_data: [[int16_t; 8]; 8],
    pub feature_mask: [core::ffi::c_uint; 8],
    pub last_active_segid: core::ffi::c_int,
    pub segid_preskip: uint8_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct segmentation_probs {
    pub pred_cdf: [[aom_cdf_prob; 3]; 3],
    pub spatial_pred_seg_cdf: [[aom_cdf_prob; 9]; 3],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1Common {
    pub current_frame: CurrentFrame,
    pub error: *mut aom_internal_error_info,
    pub width: core::ffi::c_int,
    pub height: core::ffi::c_int,
    pub render_width: core::ffi::c_int,
    pub render_height: core::ffi::c_int,
    pub superres_upscaled_width: core::ffi::c_int,
    pub superres_upscaled_height: core::ffi::c_int,
    pub superres_scale_denominator: uint8_t,
    pub buffer_removal_times: [uint32_t; 33],
    pub frame_presentation_time: uint32_t,
    pub prev_frame: *mut RefCntBuffer,
    pub cur_frame: *mut RefCntBuffer,
    pub remapped_ref_idx: [core::ffi::c_int; 8],
    pub sf_identity: scale_factors,
    pub ref_scale_factors: [scale_factors; 8],
    pub ref_frame_map: [*mut RefCntBuffer; 8],
    pub show_frame: core::ffi::c_int,
    pub showable_frame: core::ffi::c_int,
    pub show_existing_frame: core::ffi::c_int,
    pub features: FeatureFlags,
    pub mi_params: CommonModeInfoParams,
    pub quant_params: CommonQuantParams,
    pub seg: segmentation,
    pub last_frame_seg_map: *mut uint8_t,
    pub lf_info: loop_filter_info_n,
    pub lf: loopfilter,
    pub rst_info: [RestorationInfo; 3],
    pub rst_tmpbuf: *mut int32_t,
    pub rlbs: *mut RestorationLineBuffers,
    pub rst_frame: YV12_BUFFER_CONFIG,
    pub cdef_info: CdefInfo,
    pub film_grain_params: aom_film_grain_t,
    pub delta_q_info: DeltaQInfo,
    pub global_motion: [WarpedMotionParams; 8],
    pub seq_params: *mut SequenceHeader,
    pub fc: *mut FRAME_CONTEXT,
    pub default_frame_context: *mut FRAME_CONTEXT,
    pub tiles: CommonTileParams,
    pub buffer_pool: *mut BufferPool,
    pub above_contexts: CommonContexts,
    pub current_frame_id: core::ffi::c_int,
    pub ref_frame_id: [core::ffi::c_int; 8],
    pub tpl_mvs: *mut TPL_MV_REF,
    pub tpl_mvs_mem_size: core::ffi::c_int,
    pub ref_frame_sign_bias: [core::ffi::c_int; 8],
    pub ref_frame_side: [int8_t; 8],
    pub temporal_layer_id: core::ffi::c_int,
    pub spatial_layer_id: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct TPL_MV_REF {
    pub mfmv0: int_mv,
    pub ref_frame_offset: uint8_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub union int_mv {
    pub as_int: uint32_t,
    pub as_mv: MV,
    pub as_fullmv: FULLPEL_MV,
}
pub type FULLPEL_MV = fullpel_mv;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct fullpel_mv {
    pub row: int16_t,
    pub col: int16_t,
}
pub type MV = mv;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct mv {
    pub row: int16_t,
    pub col: int16_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct CommonContexts {
    pub partition: *mut *mut PARTITION_CONTEXT,
    pub entropy: [*mut *mut ENTROPY_CONTEXT; 3],
    pub txfm: *mut *mut TXFM_CONTEXT,
    pub num_planes: core::ffi::c_int,
    pub num_tile_rows: core::ffi::c_int,
    pub num_mi_cols: core::ffi::c_int,
}
pub type ENTROPY_CONTEXT = core::ffi::c_char;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct BufferPool {
    pub pool_mutex: pthread_mutex_t,
    pub cb_priv: *mut core::ffi::c_void,
    pub get_fb_cb: aom_get_frame_buffer_cb_fn_t,
    pub release_fb_cb: aom_release_frame_buffer_cb_fn_t,
    pub frame_bufs: *mut RefCntBuffer,
    pub num_frame_bufs: uint8_t,
    pub int_frame_buffers: InternalFrameBufferList,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct InternalFrameBufferList {
    pub num_internal_frame_buffers: core::ffi::c_int,
    pub int_fb: *mut InternalFrameBuffer,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct InternalFrameBuffer {
    pub data: *mut uint8_t,
    pub size: size_t,
    pub in_use: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct RefCntBuffer {
    pub ref_count: core::ffi::c_int,
    pub order_hint: core::ffi::c_uint,
    pub ref_order_hints: [core::ffi::c_uint; 7],
    pub display_order_hint: core::ffi::c_uint,
    pub ref_display_order_hint: [core::ffi::c_uint; 7],
    pub pyramid_level: core::ffi::c_uint,
    pub base_qindex: core::ffi::c_int,
    pub mvs: *mut MV_REF,
    pub seg_map: *mut uint8_t,
    pub seg: segmentation,
    pub mi_rows: core::ffi::c_int,
    pub mi_cols: core::ffi::c_int,
    pub width: core::ffi::c_int,
    pub height: core::ffi::c_int,
    pub global_motion: [WarpedMotionParams; 8],
    pub showable_frame: core::ffi::c_int,
    pub film_grain_params_present: uint8_t,
    pub film_grain_params: aom_film_grain_t,
    pub raw_frame_buffer: aom_codec_frame_buffer_t,
    pub buf: YV12_BUFFER_CONFIG,
    pub temporal_id: core::ffi::c_int,
    pub spatial_id: core::ffi::c_int,
    pub frame_type: FRAME_TYPE,
    pub interp_filter_selected: [core::ffi::c_int; 4],
    pub ref_deltas: [int8_t; 8],
    pub mode_deltas: [int8_t; 2],
    pub frame_context: FRAME_CONTEXT,
    pub filter_level: [core::ffi::c_int; 2],
}
pub type FRAME_CONTEXT = frame_contexts;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct frame_contexts {
    pub txb_skip_cdf: [[[aom_cdf_prob; 3]; 13]; 5],
    pub eob_extra_cdf: [[[[aom_cdf_prob; 3]; 9]; 2]; 5],
    pub dc_sign_cdf: [[[aom_cdf_prob; 3]; 3]; 2],
    pub eob_flag_cdf16: [[[aom_cdf_prob; 6]; 2]; 2],
    pub eob_flag_cdf32: [[[aom_cdf_prob; 7]; 2]; 2],
    pub eob_flag_cdf64: [[[aom_cdf_prob; 8]; 2]; 2],
    pub eob_flag_cdf128: [[[aom_cdf_prob; 9]; 2]; 2],
    pub eob_flag_cdf256: [[[aom_cdf_prob; 10]; 2]; 2],
    pub eob_flag_cdf512: [[[aom_cdf_prob; 11]; 2]; 2],
    pub eob_flag_cdf1024: [[[aom_cdf_prob; 12]; 2]; 2],
    pub coeff_base_eob_cdf: [[[[aom_cdf_prob; 4]; 4]; 2]; 5],
    pub coeff_base_cdf: [[[[aom_cdf_prob; 5]; 42]; 2]; 5],
    pub coeff_br_cdf: [[[[aom_cdf_prob; 5]; 21]; 2]; 5],
    pub newmv_cdf: [[aom_cdf_prob; 3]; 6],
    pub zeromv_cdf: [[aom_cdf_prob; 3]; 2],
    pub refmv_cdf: [[aom_cdf_prob; 3]; 6],
    pub drl_cdf: [[aom_cdf_prob; 3]; 3],
    pub inter_compound_mode_cdf: [[aom_cdf_prob; 9]; 8],
    pub compound_type_cdf: [[aom_cdf_prob; 3]; 22],
    pub wedge_idx_cdf: [[aom_cdf_prob; 17]; 22],
    pub interintra_cdf: [[aom_cdf_prob; 3]; 4],
    pub wedge_interintra_cdf: [[aom_cdf_prob; 3]; 22],
    pub interintra_mode_cdf: [[aom_cdf_prob; 5]; 4],
    pub motion_mode_cdf: [[aom_cdf_prob; 4]; 22],
    pub obmc_cdf: [[aom_cdf_prob; 3]; 22],
    pub palette_y_size_cdf: [[aom_cdf_prob; 8]; 7],
    pub palette_uv_size_cdf: [[aom_cdf_prob; 8]; 7],
    pub palette_y_color_index_cdf: [[[aom_cdf_prob; 9]; 5]; 7],
    pub palette_uv_color_index_cdf: [[[aom_cdf_prob; 9]; 5]; 7],
    pub palette_y_mode_cdf: [[[aom_cdf_prob; 3]; 3]; 7],
    pub palette_uv_mode_cdf: [[aom_cdf_prob; 3]; 2],
    pub comp_inter_cdf: [[aom_cdf_prob; 3]; 5],
    pub single_ref_cdf: [[[aom_cdf_prob; 3]; 6]; 3],
    pub comp_ref_type_cdf: [[aom_cdf_prob; 3]; 5],
    pub uni_comp_ref_cdf: [[[aom_cdf_prob; 3]; 3]; 3],
    pub comp_ref_cdf: [[[aom_cdf_prob; 3]; 3]; 3],
    pub comp_bwdref_cdf: [[[aom_cdf_prob; 3]; 2]; 3],
    pub txfm_partition_cdf: [[aom_cdf_prob; 3]; 21],
    pub compound_index_cdf: [[aom_cdf_prob; 3]; 6],
    pub comp_group_idx_cdf: [[aom_cdf_prob; 3]; 6],
    pub skip_mode_cdfs: [[aom_cdf_prob; 3]; 3],
    pub skip_txfm_cdfs: [[aom_cdf_prob; 3]; 3],
    pub intra_inter_cdf: [[aom_cdf_prob; 3]; 4],
    pub nmvc: nmv_context,
    pub ndvc: nmv_context,
    pub intrabc_cdf: [aom_cdf_prob; 3],
    pub seg: segmentation_probs,
    pub filter_intra_cdfs: [[aom_cdf_prob; 3]; 22],
    pub filter_intra_mode_cdf: [aom_cdf_prob; 6],
    pub switchable_restore_cdf: [aom_cdf_prob; 4],
    pub wiener_restore_cdf: [aom_cdf_prob; 3],
    pub sgrproj_restore_cdf: [aom_cdf_prob; 3],
    pub y_mode_cdf: [[aom_cdf_prob; 14]; 4],
    pub uv_mode_cdf: [[[aom_cdf_prob; 15]; 13]; 2],
    pub partition_cdf: [[aom_cdf_prob; 11]; 20],
    pub switchable_interp_cdf: [[aom_cdf_prob; 4]; 16],
    pub kf_y_cdf: [[[aom_cdf_prob; 14]; 5]; 5],
    pub angle_delta_cdf: [[aom_cdf_prob; 8]; 8],
    pub tx_size_cdf: [[[aom_cdf_prob; 4]; 3]; 4],
    pub delta_q_cdf: [aom_cdf_prob; 5],
    pub delta_lf_multi_cdf: [[aom_cdf_prob; 5]; 4],
    pub delta_lf_cdf: [aom_cdf_prob; 5],
    pub intra_ext_tx_cdf: [[[[aom_cdf_prob; 17]; 13]; 4]; 3],
    pub inter_ext_tx_cdf: [[[aom_cdf_prob; 17]; 4]; 4],
    pub cfl_sign_cdf: [aom_cdf_prob; 9],
    pub cfl_alpha_cdf: [[aom_cdf_prob; 17]; 6],
    pub initialized: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct nmv_context {
    pub joints_cdf: [aom_cdf_prob; 5],
    pub comps: [nmv_component; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct nmv_component {
    pub classes_cdf: [aom_cdf_prob; 12],
    pub class0_fp_cdf: [[aom_cdf_prob; 5]; 2],
    pub fp_cdf: [aom_cdf_prob; 5],
    pub sign_cdf: [aom_cdf_prob; 3],
    pub class0_hp_cdf: [aom_cdf_prob; 3],
    pub hp_cdf: [aom_cdf_prob; 3],
    pub class0_cdf: [aom_cdf_prob; 3],
    pub bits_cdf: [[aom_cdf_prob; 3]; 10],
}
pub type FRAME_TYPE = uint8_t;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_film_grain_t {
    pub apply_grain: core::ffi::c_int,
    pub update_parameters: core::ffi::c_int,
    pub scaling_points_y: [[core::ffi::c_int; 2]; 14],
    pub num_y_points: core::ffi::c_int,
    pub scaling_points_cb: [[core::ffi::c_int; 2]; 10],
    pub num_cb_points: core::ffi::c_int,
    pub scaling_points_cr: [[core::ffi::c_int; 2]; 10],
    pub num_cr_points: core::ffi::c_int,
    pub scaling_shift: core::ffi::c_int,
    pub ar_coeff_lag: core::ffi::c_int,
    pub ar_coeffs_y: [core::ffi::c_int; 24],
    pub ar_coeffs_cb: [core::ffi::c_int; 25],
    pub ar_coeffs_cr: [core::ffi::c_int; 25],
    pub ar_coeff_shift: core::ffi::c_int,
    pub cb_mult: core::ffi::c_int,
    pub cb_luma_mult: core::ffi::c_int,
    pub cb_offset: core::ffi::c_int,
    pub cr_mult: core::ffi::c_int,
    pub cr_luma_mult: core::ffi::c_int,
    pub cr_offset: core::ffi::c_int,
    pub overlap_flag: core::ffi::c_int,
    pub clip_to_restricted_range: core::ffi::c_int,
    pub bit_depth: core::ffi::c_uint,
    pub chroma_scaling_from_luma: core::ffi::c_int,
    pub grain_scale_shift: core::ffi::c_int,
    pub random_seed: uint16_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct WarpedMotionParams {
    pub wmmat: [int32_t; 6],
    pub alpha: int16_t,
    pub beta: int16_t,
    pub gamma: int16_t,
    pub delta: int16_t,
    pub wmtype: TransformationType,
    pub invalid: int8_t,
}
pub type TransformationType = uint8_t;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct MV_REF {
    pub mv: int_mv,
    pub ref_frame: MV_REFERENCE_FRAME,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct CommonTileParams {
    pub cols: core::ffi::c_int,
    pub rows: core::ffi::c_int,
    pub max_width_sb: core::ffi::c_int,
    pub max_height_sb: core::ffi::c_int,
    pub min_inner_width: core::ffi::c_int,
    pub uniform_spacing: core::ffi::c_int,
    pub log2_cols: core::ffi::c_int,
    pub log2_rows: core::ffi::c_int,
    pub width: core::ffi::c_int,
    pub height: core::ffi::c_int,
    pub min_log2_cols: core::ffi::c_int,
    pub min_log2_rows: core::ffi::c_int,
    pub max_log2_cols: core::ffi::c_int,
    pub max_log2_rows: core::ffi::c_int,
    pub min_log2: core::ffi::c_int,
    pub col_start_sb: [core::ffi::c_int; 65],
    pub row_start_sb: [core::ffi::c_int; 65],
    pub large_scale: core::ffi::c_uint,
    pub single_tile_decoding: core::ffi::c_uint,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct SequenceHeader {
    pub num_bits_width: core::ffi::c_int,
    pub num_bits_height: core::ffi::c_int,
    pub max_frame_width: core::ffi::c_int,
    pub max_frame_height: core::ffi::c_int,
    pub frame_id_numbers_present_flag: uint8_t,
    pub frame_id_length: core::ffi::c_int,
    pub delta_frame_id_length: core::ffi::c_int,
    pub sb_size: BLOCK_SIZE,
    pub mib_size: core::ffi::c_int,
    pub mib_size_log2: core::ffi::c_int,
    pub order_hint_info: OrderHintInfo,
    pub force_screen_content_tools: uint8_t,
    pub still_picture: uint8_t,
    pub reduced_still_picture_hdr: uint8_t,
    pub force_integer_mv: uint8_t,
    pub enable_filter_intra: uint8_t,
    pub enable_intra_edge_filter: uint8_t,
    pub enable_interintra_compound: uint8_t,
    pub enable_masked_compound: uint8_t,
    pub enable_dual_filter: uint8_t,
    pub enable_warped_motion: uint8_t,
    pub enable_superres: uint8_t,
    pub enable_cdef: uint8_t,
    pub enable_restoration: uint8_t,
    pub profile: BITSTREAM_PROFILE,
    pub bit_depth: aom_bit_depth_t,
    pub use_highbitdepth: uint8_t,
    pub monochrome: uint8_t,
    pub color_primaries: aom_color_primaries_t,
    pub transfer_characteristics: aom_transfer_characteristics_t,
    pub matrix_coefficients: aom_matrix_coefficients_t,
    pub color_range: core::ffi::c_int,
    pub subsampling_x: core::ffi::c_int,
    pub subsampling_y: core::ffi::c_int,
    pub chroma_sample_position: aom_chroma_sample_position_t,
    pub separate_uv_delta_q: uint8_t,
    pub film_grain_params_present: uint8_t,
    pub operating_points_cnt_minus_1: core::ffi::c_int,
    pub operating_point_idc: [core::ffi::c_int; 32],
    pub has_nonzero_operating_point_idc: bool,
    pub timing_info_present: core::ffi::c_int,
    pub timing_info: aom_timing_info_t,
    pub decoder_model_info_present_flag: uint8_t,
    pub decoder_model_info: aom_dec_model_info_t,
    pub display_model_info_present_flag: uint8_t,
    pub seq_level_idx: [AV1_LEVEL; 32],
    pub tier: [uint8_t; 32],
    pub op_params: [aom_dec_model_op_parameters_t; 33],
}
pub type aom_dec_model_op_parameters_t = aom_dec_model_op_parameters;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_dec_model_op_parameters {
    pub decoder_model_param_present_flag: core::ffi::c_int,
    pub bitrate: int64_t,
    pub buffer_size: int64_t,
    pub decoder_buffer_delay: uint32_t,
    pub encoder_buffer_delay: uint32_t,
    pub low_delay_mode_flag: core::ffi::c_int,
    pub display_model_param_present_flag: core::ffi::c_int,
    pub initial_display_delay: core::ffi::c_int,
}
pub type aom_dec_model_info_t = aom_dec_model_info;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_dec_model_info {
    pub num_units_in_decoding_tick: uint32_t,
    pub encoder_decoder_buffer_delay_length: core::ffi::c_int,
    pub buffer_removal_time_length: core::ffi::c_int,
    pub frame_presentation_time_length: core::ffi::c_int,
}
pub type aom_timing_info_t = aom_timing;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_timing {
    pub num_units_in_display_tick: uint32_t,
    pub time_scale: uint32_t,
    pub equal_picture_interval: core::ffi::c_int,
    pub num_ticks_per_picture: uint32_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct OrderHintInfo {
    pub enable_order_hint: core::ffi::c_int,
    pub order_hint_bits_minus_1: core::ffi::c_int,
    pub enable_dist_wtd_comp: core::ffi::c_int,
    pub enable_ref_frame_mvs: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct DeltaQInfo {
    pub delta_q_present_flag: core::ffi::c_int,
    pub delta_q_res: core::ffi::c_int,
    pub delta_lf_present_flag: core::ffi::c_int,
    pub delta_lf_res: core::ffi::c_int,
    pub delta_lf_multi: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct CdefInfo {
    pub colbuf: [*mut uint16_t; 3],
    pub linebuf: [*mut uint16_t; 3],
    pub srcbuf: *mut uint16_t,
    pub allocated_colbuf_size: [size_t; 3],
    pub allocated_linebuf_size: [size_t; 3],
    pub allocated_srcbuf_size: size_t,
    pub cdef_damping: core::ffi::c_int,
    pub nb_cdef_strengths: core::ffi::c_int,
    pub cdef_strengths: [core::ffi::c_int; 16],
    pub cdef_uv_strengths: [core::ffi::c_int; 16],
    pub cdef_bits: core::ffi::c_int,
    pub allocated_mi_rows: core::ffi::c_int,
    pub allocated_num_workers: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct RestorationLineBuffers {
    pub tmp_save_above: [[uint16_t; 392]; 3],
    pub tmp_save_below: [[uint16_t; 392]; 3],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct RestorationInfo {
    pub frame_restoration_type: RestorationType,
    pub restoration_unit_size: core::ffi::c_int,
    pub num_rest_units: core::ffi::c_int,
    pub vert_units: core::ffi::c_int,
    pub horz_units: core::ffi::c_int,
    pub unit_info: *mut RestorationUnitInfo,
    pub boundaries: RestorationStripeBoundaries,
    pub optimized_lr: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct RestorationStripeBoundaries {
    pub stripe_boundary_above: *mut uint8_t,
    pub stripe_boundary_below: *mut uint8_t,
    pub stripe_boundary_stride: core::ffi::c_int,
    pub stripe_boundary_size: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct RestorationUnitInfo {
    pub restoration_type: RestorationType,
    pub wiener_info: WienerInfo,
    pub sgrproj_info: SgrprojInfo,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct SgrprojInfo {
    pub ep: core::ffi::c_int,
    pub xqd: [core::ffi::c_int; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct WienerInfo {
    pub __aom_align_vfilter: [crate::platform::Align16; 0],

    pub vfilter: InterpKernel,
    pub __aom_align_hfilter: [crate::platform::Align16; 0],
    pub hfilter: InterpKernel,
}
pub type InterpKernel = [int16_t; 8];
#[derive(Copy, Clone)]
#[repr(C)]
pub struct loopfilter {
    pub filter_level: [core::ffi::c_int; 2],
    pub filter_level_u: core::ffi::c_int,
    pub filter_level_v: core::ffi::c_int,
    pub backup_filter_level: [core::ffi::c_int; 2],
    pub backup_filter_level_u: core::ffi::c_int,
    pub backup_filter_level_v: core::ffi::c_int,
    pub sharpness_level: core::ffi::c_int,
    pub mode_ref_delta_enabled: uint8_t,
    pub mode_ref_delta_update: uint8_t,
    pub ref_deltas: [int8_t; 8],
    pub mode_deltas: [int8_t; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct loop_filter_info_n {
    pub lfthr: [loop_filter_thresh; 64],
    pub lvl: [[[[[uint8_t; 2]; 8]; 2]; 8]; 3],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct loop_filter_thresh {
    pub __aom_align_mblim: [crate::platform::Align16; 0],

    pub mblim: [uint8_t; 16],
    pub __aom_align_lim: [crate::platform::Align16; 0],
    pub lim: [uint8_t; 16],
    pub __aom_align_hev_thr: [crate::platform::Align16; 0],
    pub hev_thr: [uint8_t; 16],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct CommonQuantParams {
    pub base_qindex: core::ffi::c_int,
    pub sharpness: core::ffi::c_int,
    pub y_dc_delta_q: core::ffi::c_int,
    pub u_dc_delta_q: core::ffi::c_int,
    pub v_dc_delta_q: core::ffi::c_int,
    pub u_ac_delta_q: core::ffi::c_int,
    pub v_ac_delta_q: core::ffi::c_int,
    pub y_dequant_QTX: [[int16_t; 2]; 8],
    pub u_dequant_QTX: [[int16_t; 2]; 8],
    pub v_dequant_QTX: [[int16_t; 2]; 8],
    pub giqmatrix: [[[*const qm_val_t; 19]; 3]; 16],
    pub gqmatrix: [[[*const qm_val_t; 19]; 3]; 16],
    pub y_iqmatrix: [[*const qm_val_t; 19]; 8],
    pub u_iqmatrix: [[*const qm_val_t; 19]; 8],
    pub v_iqmatrix: [[*const qm_val_t; 19]; 8],
    pub using_qmatrix: bool,
    pub qmatrix_level_y: core::ffi::c_int,
    pub qmatrix_level_u: core::ffi::c_int,
    pub qmatrix_level_v: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct CommonModeInfoParams {
    pub mb_rows: core::ffi::c_int,
    pub mb_cols: core::ffi::c_int,
    pub MBs: core::ffi::c_int,
    pub mi_rows: core::ffi::c_int,
    pub mi_cols: core::ffi::c_int,
    pub mi_alloc: *mut MB_MODE_INFO,
    pub mi_alloc_size: core::ffi::c_int,
    pub mi_alloc_stride: core::ffi::c_int,
    pub mi_alloc_bsize: BLOCK_SIZE,
    pub mi_grid_base: *mut *mut MB_MODE_INFO,
    pub mi_grid_size: core::ffi::c_int,
    pub mi_stride: core::ffi::c_int,
    pub tx_type_map: *mut TX_TYPE,
    pub free_mi: Option<unsafe extern "C-unwind" fn(*mut CommonModeInfoParams) -> ()>,
    pub setup_mi: Option<unsafe extern "C-unwind" fn(*mut CommonModeInfoParams) -> ()>,
    pub set_mb_mi: Option<
        unsafe extern "C-unwind" fn(
            *mut CommonModeInfoParams,
            core::ffi::c_int,
            core::ffi::c_int,
            BLOCK_SIZE,
        ) -> (),
    >,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct MB_MODE_INFO {
    pub bsize: BLOCK_SIZE,
    pub partition: PARTITION_TYPE,
    pub mode: PREDICTION_MODE,
    pub uv_mode: UV_PREDICTION_MODE,
    pub current_qindex: core::ffi::c_int,
    pub mv: [int_mv; 2],
    pub ref_frame: [MV_REFERENCE_FRAME; 2],
    pub interp_filters: int_interpfilters,
    pub motion_mode: MOTION_MODE,
    pub num_proj_ref: uint8_t,
    pub overlappable_neighbors: uint8_t,
    pub wm_params: WarpedMotionParams,
    pub interintra_mode: INTERINTRA_MODE,
    pub interintra_wedge_index: int8_t,
    pub interinter_comp: INTERINTER_COMPOUND_DATA,
    pub angle_delta: [int8_t; 2],
    pub filter_intra_mode_info: FILTER_INTRA_MODE_INFO,
    pub cfl_alpha_signs: int8_t,
    pub cfl_alpha_idx: uint8_t,
    pub palette_mode_info: PALETTE_MODE_INFO,
    pub skip_txfm: uint8_t,
    pub tx_size: TX_SIZE,
    pub inter_tx_size: [TX_SIZE; 16],
    pub delta_lf_from_base: int8_t,
    pub delta_lf: [int8_t; 4],
    pub segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength: [u8; 2],
    pub c2rust_padding: [u8; 7],
}
impl MB_MODE_INFO {
    #[inline(always)]
    pub fn segment_id(&self) -> uint8_t {
        self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[0] & 0x07
    }
    #[inline(always)]
    pub fn set_segment_id(&mut self, val: uint8_t) {
        self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[0] = (self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[0] & !0x07) | (val & 0x07);
    }
    #[inline(always)]
    pub fn seg_id_predicted(&self) -> uint8_t {
        (self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[0] >> 3) & 0x01
    }
    #[inline(always)]
    pub fn set_seg_id_predicted(&mut self, val: uint8_t) {
        self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[0] = (self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[0] & !(0x01 << 3)) | ((val & 0x01) << 3);
    }
    #[inline(always)]
    pub fn ref_mv_idx(&self) -> uint8_t {
        (self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[0] >> 4) & 0x03
    }
    #[inline(always)]
    pub fn set_ref_mv_idx(&mut self, val: uint8_t) {
        self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[0] = (self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[0] & !(0x03 << 4)) | ((val & 0x03) << 4);
    }
    #[inline(always)]
    pub fn skip_mode(&self) -> uint8_t {
        (self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[0] >> 6) & 0x01
    }
    #[inline(always)]
    pub fn set_skip_mode(&mut self, val: uint8_t) {
        self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[0] = (self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[0] & !(0x01 << 6)) | ((val & 0x01) << 6);
    }
    #[inline(always)]
    pub fn use_intrabc(&self) -> uint8_t {
        self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[0] >> 7
    }
    #[inline(always)]
    pub fn set_use_intrabc(&mut self, val: uint8_t) {
        self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[0] = (self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[0] & !(0x01 << 7)) | ((val & 0x01) << 7);
    }
    #[inline(always)]
    pub fn comp_group_idx(&self) -> uint8_t {
        self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[1] & 0x01
    }
    #[inline(always)]
    pub fn set_comp_group_idx(&mut self, val: uint8_t) {
        self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[1] = (self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[1] & !0x01) | (val & 0x01);
    }
    #[inline(always)]
    pub fn compound_idx(&self) -> uint8_t {
        (self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[1] >> 1) & 0x01
    }
    #[inline(always)]
    pub fn set_compound_idx(&mut self, val: uint8_t) {
        self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[1] = (self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[1] & !(0x01 << 1)) | ((val & 0x01) << 1);
    }
    #[inline(always)]
    pub fn use_wedge_interintra(&self) -> uint8_t {
        (self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[1] >> 2) & 0x01
    }
    #[inline(always)]
    pub fn set_use_wedge_interintra(&mut self, val: uint8_t) {
        self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[1] = (self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[1] & !(0x01 << 2)) | ((val & 0x01) << 2);
    }
    #[inline(always)]
    pub fn cdef_strength(&self) -> int8_t {
        ((self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[1] << 1) as int8_t) >> 4
    }
    #[inline(always)]
    pub fn set_cdef_strength(&mut self, val: int8_t) {
        self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[1] = (self.segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength[1] & !(0x0f << 3)) | (((val as u8) & 0x0f) << 3);
    }
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct PALETTE_MODE_INFO {
    pub palette_colors: [uint16_t; 24],
    pub palette_size: [uint8_t; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct FILTER_INTRA_MODE_INFO {
    pub filter_intra_mode: FILTER_INTRA_MODE,
    pub use_filter_intra: uint8_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct INTERINTER_COMPOUND_DATA {
    pub seg_mask: *mut uint8_t,
    pub wedge_index: int8_t,
    pub wedge_sign: int8_t,
    pub mask_type: DIFFWTD_MASK_TYPE,
    pub type_0: COMPOUND_TYPE,
}
pub type DIFFWTD_MASK_TYPE = uint8_t;
#[derive(Copy, Clone)]
#[repr(C)]
pub union int_interpfilters {
    pub as_int: uint32_t,
    pub as_filters: InterpFilters,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct InterpFilters {
    pub y_filter: uint16_t,
    pub x_filter: uint16_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct FeatureFlags {
    pub disable_cdf_update: bool,
    pub allow_high_precision_mv: bool,
    pub cur_frame_force_integer_mv: bool,
    pub allow_screen_content_tools: bool,
    pub allow_intrabc: bool,
    pub allow_warped_motion: bool,
    pub allow_ref_frame_mvs: bool,
    pub coded_lossless: bool,
    pub all_lossless: bool,
    pub reduced_tx_set_used: bool,
    pub error_resilient_mode: bool,
    pub switchable_motion_mode: bool,
    pub tx_mode: TX_MODE,
    pub interp_filter: InterpFilter,
    pub primary_ref_frame: core::ffi::c_int,
    pub byte_alignment: core::ffi::c_int,
    pub refresh_frame_context: REFRESH_FRAME_CONTEXT_MODE,
}
pub type REFRESH_FRAME_CONTEXT_MODE = uint8_t;
pub type InterpFilter = core::ffi::c_uchar;
pub const INTERP_INVALID: InterpFilter = 255;
pub const EXTRA_FILTERS: InterpFilter = 2;
pub const SWITCHABLE: InterpFilter = 4;
pub const SWITCHABLE_FILTERS: InterpFilter = 3;
pub const INTERP_FILTERS_ALL: InterpFilter = 5;
pub const MULTITAP_SHARP2: InterpFilter = 4;
pub const BILINEAR: InterpFilter = 3;
pub const MULTITAP_SHARP: InterpFilter = 2;
pub const EIGHTTAP_SMOOTH: InterpFilter = 1;
pub const EIGHTTAP_REGULAR: InterpFilter = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct scale_factors {
    pub x_scale_fp: core::ffi::c_int,
    pub y_scale_fp: core::ffi::c_int,
    pub x_step_q4: core::ffi::c_int,
    pub y_step_q4: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_internal_error_info {
    pub error_code: aom_codec_err_t,
    pub has_detail: core::ffi::c_int,
    pub detail: [core::ffi::c_char; 200],
    pub setjmp: core::ffi::c_int,
    pub jmp: jmp_buf,
}
pub type jmp_buf = crate::platform::jmp_buf;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct CurrentFrame {
    pub frame_type: FRAME_TYPE,
    pub reference_mode: REFERENCE_MODE,
    pub order_hint: core::ffi::c_uint,
    pub display_order_hint: core::ffi::c_uint,
    pub pyramid_level: core::ffi::c_uint,
    pub frame_number: core::ffi::c_uint,
    pub skip_mode_info: SkipModeInfo,
    pub refresh_frame_flags: core::ffi::c_int,
    pub frame_refs_short_signaling: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct SkipModeInfo {
    pub skip_mode_allowed: core::ffi::c_int,
    pub skip_mode_flag: core::ffi::c_int,
    pub ref_frame_idx_0: core::ffi::c_int,
    pub ref_frame_idx_1: core::ffi::c_int,
}
pub type REFERENCE_MODE = uint8_t;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct macroblockd {
    pub mi_row: core::ffi::c_int,
    pub mi_col: core::ffi::c_int,
    pub mi_stride: core::ffi::c_int,
    pub is_chroma_ref: bool,
    pub plane: [macroblockd_plane; 3],
    pub tile: TileInfo,
    pub mi: *mut *mut MB_MODE_INFO,
    pub up_available: bool,
    pub left_available: bool,
    pub chroma_up_available: bool,
    pub chroma_left_available: bool,
    pub left_mbmi: *mut MB_MODE_INFO,
    pub above_mbmi: *mut MB_MODE_INFO,
    pub chroma_left_mbmi: *mut MB_MODE_INFO,
    pub chroma_above_mbmi: *mut MB_MODE_INFO,
    pub tx_type_map: *mut uint8_t,
    pub tx_type_map_stride: core::ffi::c_int,
    pub mb_to_left_edge: core::ffi::c_int,
    pub mb_to_right_edge: core::ffi::c_int,
    pub mb_to_top_edge: core::ffi::c_int,
    pub mb_to_bottom_edge: core::ffi::c_int,
    pub block_ref_scale_factors: [*const scale_factors; 2],
    pub cur_buf: *const YV12_BUFFER_CONFIG,
    pub above_entropy_context: [*mut ENTROPY_CONTEXT; 3],
    pub left_entropy_context: [[ENTROPY_CONTEXT; 32]; 3],
    pub above_partition_context: *mut PARTITION_CONTEXT,
    pub left_partition_context: [PARTITION_CONTEXT; 32],
    pub above_txfm_context: *mut TXFM_CONTEXT,
    pub left_txfm_context: *mut TXFM_CONTEXT,
    pub left_txfm_context_buffer: [TXFM_CONTEXT; 32],
    pub wiener_info: [WienerInfo; 3],
    pub sgrproj_info: [SgrprojInfo; 3],
    pub width: uint8_t,
    pub height: uint8_t,
    pub ref_mv_stack: [[CANDIDATE_MV; 8]; 29],
    pub weight: [[uint16_t; 8]; 29],
    pub is_last_vertical_rect: bool,
    pub is_first_horizontal_rect: bool,
    pub neighbors_ref_counts: [uint8_t; 8],
    pub tile_ctx: *mut FRAME_CONTEXT,
    pub bd: core::ffi::c_int,
    pub qindex: [core::ffi::c_int; 8],
    pub lossless: [core::ffi::c_int; 8],
    pub current_base_qindex: core::ffi::c_int,
    pub cur_frame_force_integer_mv: core::ffi::c_int,
    pub error_info: *mut aom_internal_error_info,
    pub global_motion: *const WarpedMotionParams,
    pub delta_lf_from_base: int8_t,
    pub delta_lf: [int8_t; 4],
    pub cdef_transmitted: [bool; 4],
    pub seg_mask: *mut uint8_t,
    pub cfl: CFL_CTX,
    pub color_index_map_offset: [uint16_t; 2],
    pub tmp_conv_dst: *mut CONV_BUF_TYPE,
    pub tmp_obmc_bufs: [*mut uint8_t; 2],
    pub tmp_upsample_pred: *mut uint8_t,
}
pub type CONV_BUF_TYPE = uint16_t;
pub type CFL_CTX = cfl_ctx;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct cfl_ctx {
    pub recon_buf_q3: [uint16_t; 1024],
    pub ac_buf_q3: [int16_t; 1024],
    pub dc_pred_is_cached: [bool; 2],
    pub use_dc_pred_cache: bool,
    pub dc_pred_cache: [[int16_t; 32]; 2],
    pub buf_height: core::ffi::c_int,
    pub buf_width: core::ffi::c_int,
    pub are_parameters_computed: core::ffi::c_int,
    pub subsampling_x: core::ffi::c_int,
    pub subsampling_y: core::ffi::c_int,
    pub store_y: core::ffi::c_int,
}
pub type CANDIDATE_MV = candidate_mv;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct candidate_mv {
    pub this_mv: int_mv,
    pub comp_mv: int_mv,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct TileInfo {
    pub mi_row_start: core::ffi::c_int,
    pub mi_row_end: core::ffi::c_int,
    pub mi_col_start: core::ffi::c_int,
    pub mi_col_end: core::ffi::c_int,
    pub tile_row: core::ffi::c_int,
    pub tile_col: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct macroblockd_plane {
    pub plane_type: PLANE_TYPE,
    pub subsampling_x: core::ffi::c_int,
    pub subsampling_y: core::ffi::c_int,
    pub dst: buf_2d,
    pub pre: [buf_2d; 2],
    pub above_entropy_context: *mut ENTROPY_CONTEXT,
    pub left_entropy_context: *mut ENTROPY_CONTEXT,
    pub seg_dequant_QTX: [[int16_t; 2]; 8],
    pub color_index_map: *mut uint8_t,
    pub width: uint8_t,
    pub height: uint8_t,
    pub seg_iqmatrix: [[*mut qm_val_t; 19]; 8],
    pub seg_qmatrix: [[*mut qm_val_t; 19]; 8],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct buf_2d {
    pub buf: *mut uint8_t,
    pub buf0: *mut uint8_t,
    pub width: core::ffi::c_int,
    pub height: core::ffi::c_int,
    pub stride: core::ffi::c_int,
}
pub type pthread_cond_t = libc::pthread_cond_t;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct MotionModel {
    pub params: [core::ffi::c_double; 6],
    pub inliers: *mut core::ffi::c_int,
    pub num_inliers: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct FullMvLimits {
    pub col_min: core::ffi::c_int,
    pub col_max: core::ffi::c_int,
    pub row_min: core::ffi::c_int,
    pub row_max: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct SubpelMvLimits {
    pub col_min: core::ffi::c_int,
    pub col_max: core::ffi::c_int,
    pub row_min: core::ffi::c_int,
    pub row_max: core::ffi::c_int,
}
pub type SUBPEL_SEARCH_TYPE = uint8_t;
pub type C2RustUnnamed_16 = core::ffi::c_uint;
pub const FRAME_TYPES: C2RustUnnamed_16 = 4;
pub const S_FRAME: C2RustUnnamed_16 = 3;
pub const INTRA_ONLY_FRAME: C2RustUnnamed_16 = 2;
pub const INTER_FRAME: C2RustUnnamed_16 = 1;
pub const KEY_FRAME: C2RustUnnamed_16 = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct RD_STATS {
    pub rate: core::ffi::c_int,
    pub zero_rate: core::ffi::c_int,
    pub dist: int64_t,
    pub rdcost: int64_t,
    pub sse: int64_t,
    pub skip_txfm: uint8_t,
}
pub type MACROBLOCKD = macroblockd;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct RestorationTileLimits {
    pub h_start: core::ffi::c_int,
    pub h_end: core::ffi::c_int,
    pub v_start: core::ffi::c_int,
    pub v_end: core::ffi::c_int,
}
pub type rest_unit_visitor_t = Option<
    unsafe extern "C-unwind" fn(
        *const RestorationTileLimits,
        core::ffi::c_int,
        *mut core::ffi::c_void,
        *mut int32_t,
        *mut RestorationLineBuffers,
        *mut aom_internal_error_info,
    ) -> (),
>;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct FilterFrameCtxt {
    pub rsi: *const RestorationInfo,
    pub ss_x: core::ffi::c_int,
    pub ss_y: core::ffi::c_int,
    pub plane_w: core::ffi::c_int,
    pub plane_h: core::ffi::c_int,
    pub highbd: core::ffi::c_int,
    pub bit_depth: core::ffi::c_int,
    pub data8: *mut uint8_t,
    pub dst8: *mut uint8_t,
    pub data_stride: core::ffi::c_int,
    pub dst_stride: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1LrStruct {
    pub on_rest_unit: rest_unit_visitor_t,
    pub ctxt: [FilterFrameCtxt; 3],
    pub frame: *mut YV12_BUFFER_CONFIG,
    pub dst: *mut YV12_BUFFER_CONFIG,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1LrSyncData {
    pub mutex_: [*mut pthread_mutex_t; 3],
    pub cond_: [*mut pthread_cond_t; 3],
    pub cur_sb_col: [*mut core::ffi::c_int; 3],
    pub sync_range: core::ffi::c_int,
    pub rows: core::ffi::c_int,
    pub num_planes: core::ffi::c_int,
    pub num_workers: core::ffi::c_int,
    pub job_mutex: *mut pthread_mutex_t,
    pub lrworkerdata: *mut LRWorkerData,
    pub job_queue: *mut AV1LrMTInfo,
    pub jobs_enqueued: core::ffi::c_int,
    pub jobs_dequeued: core::ffi::c_int,
    pub lr_mt_exit: bool,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1LrMTInfo {
    pub v_start: core::ffi::c_int,
    pub v_end: core::ffi::c_int,
    pub lr_unit_row: core::ffi::c_int,
    pub plane: core::ffi::c_int,
    pub sync_mode: core::ffi::c_int,
    pub v_copy_start: core::ffi::c_int,
    pub v_copy_end: core::ffi::c_int,
}
pub type LRWorkerData = LoopRestorationWorkerData;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct LoopRestorationWorkerData {
    pub rst_tmpbuf: *mut int32_t,
    pub rlbs: *mut core::ffi::c_void,
    pub lr_ctxt: *mut core::ffi::c_void,
    pub do_extend_border: core::ffi::c_int,
    pub error_info: aom_internal_error_info,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct macroblock {
    pub plane: [macroblock_plane; 3],
    pub e_mbd: MACROBLOCKD,
    pub mbmi_ext: MB_MODE_INFO_EXT,
    pub mbmi_ext_frame: *mut MB_MODE_INFO_EXT_FRAME,
    pub row_ctx: *mut FRAME_CONTEXT,
    pub tile_pb_ctx: *mut FRAME_CONTEXT,
    pub cb_coef_buff: *mut CB_COEFF_BUFFER,
    pub cb_offset: [uint16_t; 2],
    pub obmc_buffer: OBMCBuffer,
    pub palette_buffer: *mut PALETTE_BUFFER,
    pub comp_rd_buffer: CompoundTypeRdBuffers,
    pub tmp_conv_dst: *mut CONV_BUF_TYPE,
    pub tmp_pred_bufs: [*mut uint8_t; 2],
    pub upsample_pred: *mut uint8_t,
    pub qindex: core::ffi::c_int,
    pub delta_qindex: core::ffi::c_int,
    pub rdmult_delta_qindex: core::ffi::c_int,
    pub rdmult_cur_qindex: core::ffi::c_int,
    pub rdmult: core::ffi::c_int,
    pub intra_sb_rdmult_modifier: core::ffi::c_int,
    pub rb: core::ffi::c_double,
    pub mb_energy: core::ffi::c_int,
    pub sb_energy_level: core::ffi::c_int,
    pub mode_costs: ModeCosts,
    pub mv_costs: *mut MvCosts,
    pub dv_costs: *mut IntraBCMVCosts,
    pub coeff_costs: CoeffCosts,
    pub errorperbit: core::ffi::c_int,
    pub sadperbit: core::ffi::c_int,
    pub seg_skip_block: core::ffi::c_int,
    pub actual_num_seg1_blocks: core::ffi::c_int,
    pub actual_num_seg2_blocks: core::ffi::c_int,
    pub cnt_zeromv: core::ffi::c_int,
    pub force_zeromv_skip_for_sb: core::ffi::c_int,
    pub force_zeromv_skip_for_blk: core::ffi::c_int,
    pub prev_segment_id: core::ffi::c_int,
    pub sb_enc: SuperBlockEnc,
    pub content_state_sb: CONTENT_STATE_SB,
    pub pred_mv_sad: [core::ffi::c_int; 8],
    pub best_pred_mv_sad: [core::ffi::c_int; 2],
    pub pred_mv0_sad: [core::ffi::c_int; 8],
    pub pred_mv1_sad: [core::ffi::c_int; 8],
    pub tpl_keep_ref_frame: [uint8_t; 8],
    pub warp_sample_info: [WARP_SAMPLE_INFO; 8],
    pub picked_ref_frames_mask: [core::ffi::c_int; 1024],
    pub nonrd_prune_ref_frame_search: core::ffi::c_int,
    pub part_search_info: PartitionSearchInfo,
    pub must_find_valid_partition: core::ffi::c_int,
    pub skip_mode: core::ffi::c_int,
    pub thresh_freq_fact: [[core::ffi::c_int; 169]; 22],
    pub winner_mode_stats: *mut WinnerModeStats,
    pub winner_mode_count: core::ffi::c_int,
    pub rd_model: TXFM_RD_MODEL,
    pub inter_modes_info: *mut inter_modes_info,
    pub compound_idx: uint8_t,
    pub comp_rd_stats: [COMP_RD_STATS; 64],
    pub comp_rd_stats_idx: core::ffi::c_int,
    pub recalc_luma_mc_data: core::ffi::c_int,
    pub intrabc_hash_info: IntraBCHashInfo,
    pub use_mb_mode_cache: core::ffi::c_int,
    pub mb_mode_cache: *const MB_MODE_INFO,
    pub pixel_gradient_info: *mut PixelLevelGradientInfo,
    pub is_sb_gradient_cached: [bool; 2],
    pub reuse_inter_pred: bool,
    pub max_mv_context: [core::ffi::c_uint; 8],
    pub mv_limits: FullMvLimits,
    pub search_site_cfg_buf: [search_site_config; 6],
    pub txfm_search_params: TxfmSearchParams,
    pub txfm_search_info: TxfmSearchInfo,
    pub color_sensitivity_sb: [uint8_t; 2],
    pub color_sensitivity_sb_g: [uint8_t; 2],
    pub color_sensitivity_sb_alt: [uint8_t; 2],
    pub color_sensitivity: [uint8_t; 2],
    pub min_dist_inter_uv: int64_t,
    pub color_palette_thresh: core::ffi::c_int,
    pub force_color_check_block_level: core::ffi::c_int,
    pub dqcoeff_buf: *mut tran_low_t,
    pub source_variance: core::ffi::c_uint,
    pub block_is_zero_sad: core::ffi::c_int,
    pub sb_me_partition: core::ffi::c_int,
    pub sb_me_block: core::ffi::c_int,
    pub sb_col_scroll: core::ffi::c_int,
    pub sb_row_scroll: core::ffi::c_int,
    pub sb_me_mv: int_mv,
    pub sb_force_fixed_part: core::ffi::c_int,
    pub pred_sse: [core::ffi::c_uint; 8],
    pub try_merge_partition: core::ffi::c_int,
    pub src_var_info_of_4x4_sub_blocks: *mut Block4x4VarInfo,
    #[cfg(debug_assertions)]
    pub last_set_offsets_loc: SetOffsetsLoc,
    pub palette_pixels: core::ffi::c_int,
    pub top_inter_tx_no_split_rd: [[int64_t; 4]; 4],
    pub sb_stats_cache: *mut SB_FIRST_PASS_STATS,
    pub sb_fp_stats: *mut SB_FIRST_PASS_STATS,
    pub top_comp_avg_est_rd: [int64_t; 5],
    pub pix_to_bottom_edge: core::ffi::c_int,
    pub pix_to_right_edge: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct SB_FIRST_PASS_STATS {
    pub x_ctx: RD_SEARCH_MACROBLOCK_CONTEXT,
    pub rd_count: RD_COUNTS,
    pub split_count: core::ffi::c_int,
    pub fc: FRAME_COUNTS,
    pub inter_mode_rd_models: [InterModeRdModel; 22],
    pub thresh_freq_fact: [[core::ffi::c_int; 169]; 22],
    pub current_qindex: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct InterModeRdModel {
    pub ready: core::ffi::c_int,
    pub a: core::ffi::c_double,
    pub b: core::ffi::c_double,
    pub dist_mean: core::ffi::c_double,
    pub ld_mean: core::ffi::c_double,
    pub sse_mean: core::ffi::c_double,
    pub sse_sse_mean: core::ffi::c_double,
    pub sse_ld_mean: core::ffi::c_double,
    pub num: core::ffi::c_int,
    pub dist_sum: core::ffi::c_double,
    pub ld_sum: core::ffi::c_double,
    pub sse_sum: core::ffi::c_double,
    pub sse_sse_sum: core::ffi::c_double,
    pub sse_ld_sum: core::ffi::c_double,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct FRAME_COUNTS {
    pub switchable_interp: [[core::ffi::c_uint; 3]; 16],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct RD_COUNTS {
    pub compound_ref_used_flag: core::ffi::c_int,
    pub skip_mode_used_flag: core::ffi::c_int,
    pub tx_type_used: [[core::ffi::c_int; 16]; 19],
    pub obmc_used: [[core::ffi::c_int; 2]; 22],
    pub warped_used: [core::ffi::c_int; 2],
    pub newmv_or_intra_blocks: core::ffi::c_int,
    pub seg_tmp_pred_cost: [uint64_t; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct RD_SEARCH_MACROBLOCK_CONTEXT {
    pub a: [ENTROPY_CONTEXT; 96],
    pub l: [ENTROPY_CONTEXT; 96],
    pub sa: [PARTITION_CONTEXT; 32],
    pub sl: [PARTITION_CONTEXT; 32],
    pub p_ta: *mut TXFM_CONTEXT,
    pub p_tl: *mut TXFM_CONTEXT,
    pub ta: [TXFM_CONTEXT; 32],
    pub tl: [TXFM_CONTEXT; 32],
}
#[cfg(debug_assertions)]
#[derive(Copy, Clone)]
#[repr(C)]
pub struct SetOffsetsLoc {
    pub mi_row: core::ffi::c_int,
    pub mi_col: core::ffi::c_int,
    pub bsize: BLOCK_SIZE,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Block4x4VarInfo {
    pub log_var: core::ffi::c_double,
    pub var: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct TxfmSearchInfo {
    pub skip_txfm: uint8_t,
    pub blk_skip: [uint8_t; 1024],
    pub tx_type_map_: [uint8_t; 1024],
    pub mb_rd_record: *mut MB_RD_RECORD,
    pub txb_split_count: core::ffi::c_uint,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct MB_RD_RECORD {
    pub mb_rd_info: [MB_RD_INFO; 8],
    pub index_start: core::ffi::c_int,
    pub num: core::ffi::c_int,
    pub crc_calculator: CRC32C,
}
pub type CRC32C = _CRC32C;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct _CRC32C {
    pub table: [[uint32_t; 256]; 8],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct MB_RD_INFO {
    pub tx_size: TX_SIZE,
    pub inter_tx_size: [TX_SIZE; 16],
    pub blk_skip: [uint8_t; 1024],
    pub tx_type_map: [uint8_t; 1024],
    pub rd_stats: RD_STATS,
    pub hash_value: uint32_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct TxfmSearchParams {
    pub use_default_intra_tx_type: core::ffi::c_int,
    pub use_derived_intra_tx_type_set: core::ffi::c_int,
    pub default_inter_tx_type_prob_thresh: core::ffi::c_int,
    pub prune_2d_txfm_mode: core::ffi::c_int,
    pub coeff_opt_thresholds: [core::ffi::c_uint; 2],
    pub tx_domain_dist_threshold: core::ffi::c_uint,
    pub tx_size_search_method: TX_SIZE_SEARCH_METHOD,
    pub use_transform_domain_distortion: core::ffi::c_uint,
    pub skip_txfm_level: core::ffi::c_uint,
    pub tx_mode_search_type: TX_MODE,
    pub predict_dc_level: core::ffi::c_uint,
    pub use_qm_dist_metric: core::ffi::c_int,
    pub mode_eval_type: core::ffi::c_int,
    pub nn_prune_depths_for_intra_tx: TX_PRUNE_TYPE,
    pub enable_nn_prune_intra_tx_depths: bool,
}
pub type TX_PRUNE_TYPE = uint8_t;
pub type TX_SIZE_SEARCH_METHOD = uint8_t;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct search_site_config {
    pub site: [[search_site; 17]; 22],
    pub num_search_steps: core::ffi::c_int,
    pub searches_per_step: [core::ffi::c_int; 22],
    pub radius: [core::ffi::c_int; 22],
    pub stride: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct search_site {
    pub mv: FULLPEL_MV,
    pub offset: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct PixelLevelGradientInfo {
    pub abs_dx_abs_dy_sum: uint16_t,
    pub hist_bin_idx: int8_t,
    pub is_dx_zero: bool,
}
pub type IntraBCHashInfo = intrabc_hash_info;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct intrabc_hash_info {
    pub hash_value_buffer: [*mut uint32_t; 2],
    pub intrabc_hash_table: hash_table,
    pub crc_calculator: CRC32C,
    pub crc_initialized: core::ffi::c_int,
}
pub type hash_table = _hash_table;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct _hash_table {
    pub p_lookup_table: *mut *mut Vector,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Vector {
    pub size: size_t,
    pub capacity: size_t,
    pub element_size: size_t,
    pub data: *mut core::ffi::c_void,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct COMP_RD_STATS {
    pub rate: [int32_t; 4],
    pub dist: [int64_t; 4],
    pub model_rate: [int32_t; 4],
    pub model_dist: [int64_t; 4],
    pub comp_rs2: [core::ffi::c_int; 4],
    pub mv: [int_mv; 2],
    pub ref_frames: [MV_REFERENCE_FRAME; 2],
    pub mode: PREDICTION_MODE,
    pub filter: int_interpfilters,
    pub ref_mv_idx: core::ffi::c_int,
    pub is_global: [core::ffi::c_int; 2],
    pub interinter_comp: INTERINTER_COMPOUND_DATA,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct inter_modes_info {
    pub num: core::ffi::c_int,
    pub mbmi_arr: [MB_MODE_INFO; 1024],
    pub mode_rate_arr: [core::ffi::c_int; 1024],
    pub sse_arr: [int64_t; 1024],
    pub est_rd_arr: [int64_t; 1024],
    pub rd_idx_pair_arr: [RdIdxPair; 1024],
    pub rd_cost_arr: [RD_STATS; 1024],
    pub rd_cost_y_arr: [RD_STATS; 1024],
    pub rd_cost_uv_arr: [RD_STATS; 1024],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct RdIdxPair {
    pub idx: core::ffi::c_int,
    pub rd: int64_t,
}
pub type TXFM_RD_MODEL = uint8_t;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct WinnerModeStats {
    pub mbmi: MB_MODE_INFO,
    pub rd_cost: RD_STATS,
    pub rd: int64_t,
    pub rate_y: core::ffi::c_int,
    pub rate_uv: core::ffi::c_int,
    pub color_index_map: [uint8_t; 16384],
    pub mode_index: THR_MODES,
}
pub type THR_MODES = uint8_t;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct PartitionSearchInfo {
    pub quad_tree_idx: core::ffi::c_int,
    pub cnn_output_valid: core::ffi::c_int,
    pub cnn_buffer: [core::ffi::c_float; 1636],
    pub log_q: core::ffi::c_float,
    pub variance_low: [uint8_t; 105],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct WARP_SAMPLE_INFO {
    pub num: core::ffi::c_int,
    pub pts: [core::ffi::c_int; 16],
    pub pts_inref: [core::ffi::c_int; 16],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct CONTENT_STATE_SB {
    pub source_sad_nonrd: SOURCE_SAD,
    pub source_sad_rd: SOURCE_SAD,
    pub lighting_change: core::ffi::c_int,
    pub low_sumdiff: core::ffi::c_int,
}
pub type SOURCE_SAD = core::ffi::c_uint;
pub const kHighSad: SOURCE_SAD = 4;
pub const kMedSad: SOURCE_SAD = 3;
pub const kLowSad: SOURCE_SAD = 2;
pub const kVeryLowSad: SOURCE_SAD = 1;
pub const kZeroSad: SOURCE_SAD = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct SuperBlockEnc {
    pub min_partition_size: BLOCK_SIZE,
    pub max_partition_size: BLOCK_SIZE,
    pub tpl_data_count: core::ffi::c_int,
    pub tpl_inter_cost: [int64_t; 64],
    pub tpl_intra_cost: [int64_t; 64],
    pub tpl_mv: [[int_mv; 7]; 64],
    pub tpl_stride: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct CoeffCosts {
    pub coeff_costs: [[LV_MAP_COEFF_COST; 2]; 5],
    pub eob_costs: [[LV_MAP_EOB_COST; 2]; 7],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct LV_MAP_EOB_COST {
    pub eob_cost: [[core::ffi::c_int; 11]; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct LV_MAP_COEFF_COST {
    pub txb_skip_cost: [[core::ffi::c_int; 2]; 13],
    pub base_eob_cost: [[core::ffi::c_int; 3]; 4],
    pub base_cost: [[core::ffi::c_int; 8]; 42],
    pub eob_extra_cost: [[core::ffi::c_int; 2]; 9],
    pub dc_sign_cost: [[core::ffi::c_int; 2]; 3],
    pub lps_cost: [[core::ffi::c_int; 26]; 21],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct IntraBCMVCosts {
    pub joint_mv: [core::ffi::c_int; 4],
    pub dv_costs_alloc: [[core::ffi::c_int; 32767]; 2],
    pub dv_costs: [*mut core::ffi::c_int; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct MvCosts {
    pub nmv_joint_cost: [core::ffi::c_int; 4],
    pub nmv_cost_alloc: [[core::ffi::c_int; 32767]; 2],
    pub nmv_cost_hp_alloc: [[core::ffi::c_int; 32767]; 2],
    pub nmv_cost: [*mut core::ffi::c_int; 2],
    pub nmv_cost_hp: [*mut core::ffi::c_int; 2],
    pub mv_cost_stack: *mut *mut core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct ModeCosts {
    pub partition_cost: [[core::ffi::c_int; 10]; 20],
    pub mbmode_cost: [[core::ffi::c_int; 13]; 4],
    pub y_mode_costs: [[[core::ffi::c_int; 13]; 13]; 13],
    pub intra_uv_mode_cost: [[[core::ffi::c_int; 14]; 13]; 2],
    pub filter_intra_cost: [[core::ffi::c_int; 2]; 22],
    pub filter_intra_mode_cost: [core::ffi::c_int; 5],
    pub angle_delta_cost: [[core::ffi::c_int; 7]; 8],
    pub cfl_cost: [[[core::ffi::c_int; 16]; 2]; 8],
    pub intrabc_cost: [core::ffi::c_int; 2],
    pub palette_y_size_cost: [[core::ffi::c_int; 7]; 7],
    pub palette_uv_size_cost: [[core::ffi::c_int; 7]; 7],
    pub palette_y_color_cost: [[[core::ffi::c_int; 8]; 5]; 7],
    pub palette_uv_color_cost: [[[core::ffi::c_int; 8]; 5]; 7],
    pub palette_y_mode_cost: [[[core::ffi::c_int; 2]; 3]; 7],
    pub palette_uv_mode_cost: [[core::ffi::c_int; 2]; 2],
    pub skip_mode_cost: [[core::ffi::c_int; 2]; 3],
    pub newmv_mode_cost: [[core::ffi::c_int; 2]; 6],
    pub zeromv_mode_cost: [[core::ffi::c_int; 2]; 2],
    pub refmv_mode_cost: [[core::ffi::c_int; 2]; 6],
    pub drl_mode_cost0: [[core::ffi::c_int; 2]; 3],
    pub single_ref_cost: [[[core::ffi::c_int; 2]; 6]; 3],
    pub comp_inter_cost: [[core::ffi::c_int; 2]; 5],
    pub comp_ref_type_cost: [[core::ffi::c_int; 3]; 5],
    pub uni_comp_ref_cost: [[[core::ffi::c_int; 3]; 3]; 3],
    pub comp_ref_cost: [[[core::ffi::c_int; 2]; 3]; 3],
    pub comp_bwdref_cost: [[[core::ffi::c_int; 2]; 2]; 3],
    pub intra_inter_cost: [[core::ffi::c_int; 2]; 4],
    pub inter_compound_mode_cost: [[core::ffi::c_int; 8]; 8],
    pub compound_type_cost: [[core::ffi::c_int; 2]; 22],
    pub wedge_idx_cost: [[core::ffi::c_int; 16]; 22],
    pub interintra_cost: [[core::ffi::c_int; 2]; 4],
    pub wedge_interintra_cost: [[core::ffi::c_int; 2]; 22],
    pub interintra_mode_cost: [[core::ffi::c_int; 4]; 4],
    pub comp_idx_cost: [[core::ffi::c_int; 2]; 6],
    pub comp_group_idx_cost: [[core::ffi::c_int; 2]; 6],
    pub motion_mode_cost: [[core::ffi::c_int; 3]; 22],
    pub motion_mode_cost1: [[core::ffi::c_int; 2]; 22],
    pub switchable_interp_costs: [[core::ffi::c_int; 3]; 16],
    pub skip_txfm_cost: [[core::ffi::c_int; 2]; 3],
    pub tx_size_cost: [[[core::ffi::c_int; 5]; 3]; 4],
    pub txfm_partition_cost: [[core::ffi::c_int; 2]; 21],
    pub inter_tx_type_costs: [[[core::ffi::c_int; 16]; 4]; 4],
    pub intra_tx_type_costs: [[[[core::ffi::c_int; 16]; 13]; 4]; 3],
    pub switchable_restore_cost: [core::ffi::c_int; 3],
    pub wiener_restore_cost: [core::ffi::c_int; 2],
    pub sgrproj_restore_cost: [core::ffi::c_int; 2],
    pub tmp_pred_cost: [[core::ffi::c_int; 2]; 3],
    pub spatial_pred_cost: [[core::ffi::c_int; 8]; 3],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct CompoundTypeRdBuffers {
    pub pred0: *mut uint8_t,
    pub pred1: *mut uint8_t,
    pub residual1: *mut int16_t,
    pub diff10: *mut int16_t,
    pub tmp_best_mask_buf: *mut uint8_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct PALETTE_BUFFER {
    pub best_palette_color_map: [uint8_t; 4096],
    pub kmeans_data_buf: [int16_t; 8192],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct OBMCBuffer {
    pub wsrc: *mut int32_t,
    pub mask: *mut int32_t,
    pub above_pred: *mut uint8_t,
    pub left_pred: *mut uint8_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct CB_COEFF_BUFFER {
    pub tcoeff: [*mut tran_low_t; 3],
    pub eobs: [*mut uint16_t; 3],
    pub entropy_ctx: [*mut uint8_t; 3],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct MB_MODE_INFO_EXT_FRAME {
    pub ref_mv_stack: [CANDIDATE_MV; 4],
    pub weight: [uint16_t; 4],
    pub ref_mv_count: uint8_t,
    pub global_mvs: [int_mv; 8],
    pub mode_context: int16_t,
    pub cb_offset: [uint16_t; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct MB_MODE_INFO_EXT {
    pub ref_mv_stack: [[CANDIDATE_MV; 4]; 29],
    pub weight: [[uint16_t; 4]; 29],
    pub ref_mv_count: [uint8_t; 29],
    pub global_mvs: [int_mv; 8],
    pub mode_context: [int16_t; 29],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct macroblock_plane {
    pub src_diff: *mut int16_t,
    pub dqcoeff: *mut tran_low_t,
    pub qcoeff: *mut tran_low_t,
    pub coeff: *mut tran_low_t,
    pub eobs: *mut uint16_t,
    pub txb_entropy_ctx: *mut uint8_t,
    pub src: buf_2d,
    pub quant_fp_QTX: *const int16_t,
    pub round_fp_QTX: *const int16_t,
    pub quant_QTX: *const int16_t,
    pub round_QTX: *const int16_t,
    pub quant_shift_QTX: *const int16_t,
    pub zbin_QTX: *const int16_t,
    pub dequant_QTX: *const int16_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_variance_vtable {
    pub sdf: aom_sad_fn_t,
    pub sdsf: aom_sad_fn_t,
    pub sdaf: aom_sad_avg_fn_t,
    pub vf: aom_variance_fn_t,
    pub svf: aom_subpixvariance_fn_t,
    pub svaf: aom_subp_avg_variance_fn_t,
    pub sdx4df: aom_sad_multi_d_fn_t,
    pub sdx3df: aom_sad_multi_d_fn_t,
    pub sdsx4df: aom_sad_multi_d_fn_t,
    pub msdf: aom_masked_sad_fn_t,
    pub msvf: aom_masked_subpixvariance_fn_t,
    pub osdf: aom_obmc_sad_fn_t,
    pub ovf: aom_obmc_variance_fn_t,
    pub osvf: aom_obmc_subpixvariance_fn_t,
}
pub type aom_obmc_subpixvariance_fn_t = Option<
    unsafe extern "C-unwind" fn(
        *const uint8_t,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        *const int32_t,
        *const int32_t,
        *mut core::ffi::c_uint,
    ) -> core::ffi::c_uint,
>;
pub type aom_obmc_variance_fn_t = Option<
    unsafe extern "C-unwind" fn(
        *const uint8_t,
        core::ffi::c_int,
        *const int32_t,
        *const int32_t,
        *mut core::ffi::c_uint,
    ) -> core::ffi::c_uint,
>;
pub type aom_obmc_sad_fn_t = Option<
    unsafe extern "C-unwind" fn(
        *const uint8_t,
        core::ffi::c_int,
        *const int32_t,
        *const int32_t,
    ) -> core::ffi::c_uint,
>;
pub type aom_masked_subpixvariance_fn_t = Option<
    unsafe extern "C-unwind" fn(
        *const uint8_t,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        *const uint8_t,
        core::ffi::c_int,
        *const uint8_t,
        *const uint8_t,
        core::ffi::c_int,
        core::ffi::c_int,
        *mut core::ffi::c_uint,
    ) -> core::ffi::c_uint,
>;
pub type aom_masked_sad_fn_t = Option<
    unsafe extern "C-unwind" fn(
        *const uint8_t,
        core::ffi::c_int,
        *const uint8_t,
        core::ffi::c_int,
        *const uint8_t,
        *const uint8_t,
        core::ffi::c_int,
        core::ffi::c_int,
    ) -> core::ffi::c_uint,
>;
pub type aom_sad_multi_d_fn_t = Option<
    unsafe extern "C-unwind" fn(
        *const uint8_t,
        core::ffi::c_int,
        *const *const uint8_t,
        core::ffi::c_int,
        *mut core::ffi::c_uint,
    ) -> (),
>;
pub type aom_subp_avg_variance_fn_t = Option<
    unsafe extern "C-unwind" fn(
        *const uint8_t,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        *const uint8_t,
        core::ffi::c_int,
        *mut core::ffi::c_uint,
        *const uint8_t,
    ) -> core::ffi::c_uint,
>;
pub type aom_subpixvariance_fn_t = Option<
    unsafe extern "C-unwind" fn(
        *const uint8_t,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        *const uint8_t,
        core::ffi::c_int,
        *mut core::ffi::c_uint,
    ) -> core::ffi::c_uint,
>;
pub type aom_variance_fn_t = Option<
    unsafe extern "C-unwind" fn(
        *const uint8_t,
        core::ffi::c_int,
        *const uint8_t,
        core::ffi::c_int,
        *mut core::ffi::c_uint,
    ) -> core::ffi::c_uint,
>;
pub type aom_sad_avg_fn_t = Option<
    unsafe extern "C-unwind" fn(
        *const uint8_t,
        core::ffi::c_int,
        *const uint8_t,
        core::ffi::c_int,
        *const uint8_t,
    ) -> core::ffi::c_uint,
>;
pub type aom_sad_fn_t = Option<
    unsafe extern "C-unwind" fn(
        *const uint8_t,
        core::ffi::c_int,
        *const uint8_t,
        core::ffi::c_int,
    ) -> core::ffi::c_uint,
>;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AVxWorker {
    pub impl_: *mut AVxWorkerImpl,
    pub status_: AVxWorkerStatus,
    pub thread_name: *const core::ffi::c_char,
    pub hook: AVxWorkerHook,
    pub data1: *mut core::ffi::c_void,
    pub data2: *mut core::ffi::c_void,
    pub had_error: core::ffi::c_int,
}
pub type AVxWorkerHook = Option<
    unsafe extern "C-unwind" fn(
        *mut core::ffi::c_void,
        *mut core::ffi::c_void,
    ) -> core::ffi::c_int,
>;
pub type AVxWorkerStatus = core::ffi::c_uint;
pub const AVX_WORKER_STATUS_WORKING: AVxWorkerStatus = 2;
pub const AVX_WORKER_STATUS_OK: AVxWorkerStatus = 1;
pub const AVX_WORKER_STATUS_NOT_OK: AVxWorkerStatus = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_codec_pkt_list {
    pub cnt: core::ffi::c_uint,
    pub max: core::ffi::c_uint,
    pub pkts: [aom_codec_cx_pkt; 1],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1CdefWorker {
    pub cm: *mut AV1_COMMON,
    pub xd: *mut MACROBLOCKD,
    pub colbuf: [*mut uint16_t; 3],
    pub srcbuf: *mut uint16_t,
    pub linebuf: [*mut uint16_t; 3],
    pub cdef_init_fb_row_fn: cdef_init_fb_row_t,
    pub do_extend_border: core::ffi::c_int,
    pub error_info: aom_internal_error_info,
}
pub type cdef_init_fb_row_t = Option<
    unsafe extern "C-unwind" fn(
        *const AV1_COMMON,
        *const MACROBLOCKD,
        *mut CdefBlockInfo,
        *mut *mut uint16_t,
        *mut uint16_t,
        *mut AV1CdefSyncData,
        core::ffi::c_int,
    ) -> (),
>;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1CdefSyncData {
    pub mutex_: *mut pthread_mutex_t,
    pub cdef_row_mt: *mut AV1CdefRowSync,
    pub end_of_frame: core::ffi::c_int,
    pub fbr: core::ffi::c_int,
    pub fbc: core::ffi::c_int,
    pub cdef_mt_exit: bool,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1CdefRowSync {
    pub row_mutex_: *mut pthread_mutex_t,
    pub row_cond_: *mut pthread_cond_t,
    pub is_row_done: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct CdefBlockInfo {
    pub src: *mut uint16_t,
    pub top_linebuf: [*mut uint16_t; 3],
    pub bot_linebuf: [*mut uint16_t; 3],
    pub dst: *mut uint8_t,
    pub dlist: [cdef_list; 256],
    pub xdec: core::ffi::c_int,
    pub ydec: core::ffi::c_int,
    pub mi_wide_l2: core::ffi::c_int,
    pub mi_high_l2: core::ffi::c_int,
    pub frame_boundary: [core::ffi::c_int; 4],
    pub damping: core::ffi::c_int,
    pub coeff_shift: core::ffi::c_int,
    pub level: core::ffi::c_int,
    pub sec_strength: core::ffi::c_int,
    pub cdef_count: core::ffi::c_int,
    pub dir: [[core::ffi::c_int; 16]; 16],
    pub var: [[core::ffi::c_int; 16]; 16],
    pub dst_stride: core::ffi::c_int,
    pub coffset: core::ffi::c_int,
    pub roffset: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct cdef_list {
    pub by: uint8_t,
    pub bx: uint8_t,
}
pub type AV1_COMMON = AV1Common;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1_DEBLOCKING_PARAMETERS {
    pub filter_length: uint8_t,
    pub lfthr: *const loop_filter_thresh,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct LoopFilterWorkerData {
    pub frame_buffer: *mut YV12_BUFFER_CONFIG,
    pub cm: *mut AV1Common,
    pub planes: [macroblockd_plane; 3],
    pub xd: *mut MACROBLOCKD,
    pub params_buf: [AV1_DEBLOCKING_PARAMETERS; 32],
    pub tx_buf: [TX_SIZE; 32],
    pub error_info: aom_internal_error_info,
}
pub type LFWorkerData = LoopFilterWorkerData;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1LfSyncData {
    pub mutex_: [*mut pthread_mutex_t; 3],
    pub cond_: [*mut pthread_cond_t; 3],
    pub cur_sb_col: [*mut core::ffi::c_int; 3],
    pub sync_range: core::ffi::c_int,
    pub rows: core::ffi::c_int,
    pub lfdata: *mut LFWorkerData,
    pub num_workers: core::ffi::c_int,
    pub job_mutex: *mut pthread_mutex_t,
    pub job_queue: *mut AV1LfMTInfo,
    pub jobs_enqueued: core::ffi::c_int,
    pub jobs_dequeued: core::ffi::c_int,
    pub lf_mt_exit: bool,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1LfMTInfo {
    pub mi_row: core::ffi::c_int,
    pub plane: core::ffi::c_int,
    pub dir: core::ffi::c_int,
    pub lpf_opt_level: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_film_grain_table_entry_t {
    pub params: aom_film_grain_t,
    pub start_time: int64_t,
    pub end_time: int64_t,
    pub next: *mut aom_film_grain_table_entry_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_film_grain_table_t {
    pub head: *mut aom_film_grain_table_entry_t,
    pub tail: *mut aom_film_grain_table_entry_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1_COMP {
    pub ppi: *mut AV1_PRIMARY,
    pub enc_quant_dequant_params: EncQuantDequantParams,
    pub td: ThreadData,
    pub counts: FRAME_COUNTS,
    pub mbmi_ext_info: MBMIExtFrameBufferInfo,
    pub coeff_buffer_base: *mut CB_COEFF_BUFFER,
    pub coeff_buffer_pool: CoeffBufferPool,
    pub common: AV1_COMMON,
    pub oxcf: AV1EncoderConfig,
    pub optimize_seg_arr: [TRELLIS_OPT_TYPE; 8],
    pub source: *mut YV12_BUFFER_CONFIG,
    pub last_source: *mut YV12_BUFFER_CONFIG,
    pub unscaled_source: *mut YV12_BUFFER_CONFIG,
    pub scaled_source: YV12_BUFFER_CONFIG,
    pub unscaled_last_source: *mut YV12_BUFFER_CONFIG,
    pub scaled_last_source: YV12_BUFFER_CONFIG,
    pub unfiltered_source: *mut YV12_BUFFER_CONFIG,
    pub orig_source: YV12_BUFFER_CONFIG,
    pub skip_tpl_setup_stats: core::ffi::c_int,
    pub cb_delta_rdmult_enabled: core::ffi::c_int,
    pub tpl_rdmult_scaling_factors: *mut core::ffi::c_double,
    pub tf_ctx: TemporalFilterCtx,
    pub cdef_search_ctx: *mut CdefSearchCtx,
    pub force_intpel_info: ForceIntegerMVInfo,
    pub scaled_ref_buf: [*mut RefCntBuffer; 7],
    pub last_show_frame_buf: *mut RefCntBuffer,
    pub refresh_frame: RefreshFrameInfo,
    pub rt_reduce_num_ref_buffers: core::ffi::c_int,
    pub ext_flags: ExternalFlags,
    pub last_frame_uf: YV12_BUFFER_CONFIG,
    pub trial_frame_rst: YV12_BUFFER_CONFIG,
    pub ambient_err: int64_t,
    pub rd: RD_OPT,
    pub coding_context: CODING_CONTEXT,
    pub gm_info: GlobalMotionInfo,
    pub winner_mode_params: WinnerModeParams,
    pub time_stamps: TimeStamps,
    pub rc: RATE_CONTROL,
    pub framerate: core::ffi::c_double,
    pub ref_frame_flags: core::ffi::c_int,
    pub speed: core::ffi::c_int,
    pub sf: SPEED_FEATURES,
    pub mv_search_params: MotionVectorSearchParams,
    pub all_one_sided_refs: core::ffi::c_int,
    pub enc_seg: EncSegmentationInfo,
    pub cyclic_refresh: *mut CYCLIC_REFRESH,
    pub active_map: ActiveMap,
    pub gf_frame_index: core::ffi::c_uchar,
    pub droppable: core::ffi::c_int,
    pub frame_info: FRAME_INFO,
    pub frame_index_set: FRAME_INDEX_SET,
    pub data_alloc_width: core::ffi::c_int,
    pub data_alloc_height: core::ffi::c_int,
    pub initial_mbs: core::ffi::c_int,
    pub frame_size_related_setup_done: bool,
    pub last_coded_width: core::ffi::c_int,
    pub last_coded_height: core::ffi::c_int,
    pub resize_pending_params: ResizePendingParams,
    pub tile_data: *mut TileDataEnc,
    pub allocated_tiles: core::ffi::c_int,
    pub token_info: TokenInfo,
    pub vaq_refresh: core::ffi::c_int,
    pub vbp_info: VarBasedPartitionInfo,
    pub num_frame_recode: core::ffi::c_int,
    pub frame_new_probs: [FrameProbInfo; 10],
    pub do_update_frame_probs_txtype: [core::ffi::c_int; 10],
    pub do_update_frame_probs_obmc: [core::ffi::c_int; 10],
    pub do_update_frame_probs_warp: [core::ffi::c_int; 10],
    pub do_update_frame_probs_interpfilter: [core::ffi::c_int; 10],
    pub new_framerate: core::ffi::c_double,
    pub do_update_vbr_bits_off_target_fast: core::ffi::c_int,
    pub mt_info: MultiThreadInfo,
    pub existing_fb_idx_to_show: core::ffi::c_int,
    pub intrabc_used: core::ffi::c_int,
    pub prune_ref_frame_mask: core::ffi::c_int,
    pub keep_single_ref_frame_mask: core::ffi::c_int,
    pub keep_comp_ref_frame_mask: core::ffi::c_int,
    pub lr_ctxt: AV1LrStruct,
    pub pick_lr_ctxt: AV1LrPickStruct,
    pub film_grain_table: *mut aom_film_grain_table_t,
    pub denoise_and_model: *mut aom_denoise_and_model_t,
    pub interp_search_flags: InterpSearchFlags,
    pub use_screen_content_tools: core::ffi::c_int,
    pub is_screen_content_type: core::ffi::c_int,
    pub frame_header_count: core::ffi::c_int,
    pub deltaq_used: core::ffi::c_int,
    pub ref_frame_dist_info: RefFrameDistanceInfo,
    pub ssim_rdmult_scaling_factors: *mut core::ffi::c_double,
    pub svc: SVC,
    pub compressor_stage: COMPRESSOR_STAGE,
    pub last_frame_type: FRAME_TYPE,
    pub num_tg: core::ffi::c_int,
    pub superres_mode: aom_superres_mode,
    pub firstpass_data: FirstPassData,
    pub noise_estimate: NOISE_ESTIMATE,
    pub consec_zero_mv: *mut uint8_t,
    pub consec_zero_mv_alloc_size: core::ffi::c_int,
    pub fp_block_size: BLOCK_SIZE,
    pub sb_counter: core::ffi::c_int,
    pub ext_part_controller: ExtPartController,
    pub mv_stats: MV_STATS,
    pub ref_refresh_index: core::ffi::c_int,
    pub refresh_idx_available: bool,
    pub ref_idx_to_skip: core::ffi::c_int,
    pub do_frame_data_update: bool,
    pub mb_weber_stats: *mut WeberStats,
    pub prep_rate_estimates: *mut core::ffi::c_int,
    pub ext_rate_distribution: *mut core::ffi::c_double,
    pub ext_rate_scale: core::ffi::c_double,
    pub weber_bsize: BLOCK_SIZE,
    pub norm_wiener_variance: int64_t,
    pub mb_delta_q: *mut core::ffi::c_int,
    pub is_dropped_frame: bool,
    pub twopass_frame: TWO_PASS_FRAME,
    pub second_pass_log_stream: *mut FILE,
    pub src_sad_blk_64x64: *mut uint64_t,
    pub src_sad_blk_alloc_size: core::ffi::c_int,
    pub rec_sse: uint64_t,
    pub use_ducky_encode: core::ffi::c_int,
    pub ducky_encode_info: DuckyEncodeInfo,
    pub frames_since_last_update: core::ffi::c_int,
    pub zeromv_skip_thresh_exit_part: [core::ffi::c_uint; 22],
    pub alloc_pyramid: bool,
    pub palette_pixel_num: core::ffi::c_int,
    pub scaled_last_source_available: core::ffi::c_int,
    pub roi: aom_roi_map_t,
    pub ext_ratectrl: AOM_EXT_RATECTRL,
    pub extrc_tpl_gop_stats: AomTplGopStats,
    pub do_border_pad: bool,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AOM_EXT_RATECTRL {
    pub ready: core::ffi::c_int,
    pub ext_rdmult: core::ffi::c_int,
    pub use_delta_q: core::ffi::c_int,
    pub model: aom_rc_model_t,
    pub funcs: aom_rc_funcs_t,
    pub ratectrl_config: aom_rc_config_t,
    pub rc_firstpass_stats: aom_rc_firstpass_stats_t,
    pub sb_params_list: *mut aom_sb_params,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct DuckyEncodeInfo {
    pub frame_info: DuckyEncodeFrameInfo,
    pub frame_result: DuckyEncodeFrameResult,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct DuckyEncodeFrameResult {
    pub global_order_idx: core::ffi::c_int,
    pub q_index: core::ffi::c_int,
    pub rdmult: core::ffi::c_int,
    pub rate: core::ffi::c_int,
    pub dist: int64_t,
    pub psnr: core::ffi::c_double,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct DuckyEncodeFrameInfo {
    pub qp_mode: DUCKY_ENCODE_FRAME_MODE,
    pub gop_mode: DUCKY_ENCODE_GOP_MODE,
    pub q_index: core::ffi::c_int,
    pub rdmult: core::ffi::c_int,
    pub superblock_encode_qindex: *mut core::ffi::c_int,
    pub superblock_encode_rdmult: *mut core::ffi::c_int,
    pub delta_q_enabled: core::ffi::c_int,
}
pub type DUCKY_ENCODE_GOP_MODE = uint8_t;
pub type DUCKY_ENCODE_FRAME_MODE = uint8_t;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct TWO_PASS_FRAME {
    pub stats_in: *const FIRSTPASS_STATS,
    pub this_frame: *const FIRSTPASS_STATS,
    pub mb_av_energy: core::ffi::c_double,
    pub fr_content_type: FRAME_CONTENT_TYPE,
    pub frame_avg_haar_energy: core::ffi::c_double,
}
pub type FRAME_CONTENT_TYPE = uint8_t;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct FIRSTPASS_STATS {
    pub frame: core::ffi::c_double,
    pub weight: core::ffi::c_double,
    pub intra_error: core::ffi::c_double,
    pub frame_avg_wavelet_energy: core::ffi::c_double,
    pub coded_error: core::ffi::c_double,
    pub sr_coded_error: core::ffi::c_double,
    pub lt_coded_error: core::ffi::c_double,
    pub pcnt_inter: core::ffi::c_double,
    pub pcnt_motion: core::ffi::c_double,
    pub pcnt_second_ref: core::ffi::c_double,
    pub pcnt_neutral: core::ffi::c_double,
    pub intra_skip_pct: core::ffi::c_double,
    pub inactive_zone_rows: core::ffi::c_double,
    pub inactive_zone_cols: core::ffi::c_double,
    pub MVr: core::ffi::c_double,
    pub mvr_abs: core::ffi::c_double,
    pub MVc: core::ffi::c_double,
    pub mvc_abs: core::ffi::c_double,
    pub MVrv: core::ffi::c_double,
    pub MVcv: core::ffi::c_double,
    pub mv_in_out_count: core::ffi::c_double,
    pub new_mv_count: core::ffi::c_double,
    pub duration: core::ffi::c_double,
    pub count: core::ffi::c_double,
    pub raw_error_stdev: core::ffi::c_double,
    pub is_flash: int64_t,
    pub noise_var: core::ffi::c_double,
    pub cor_coeff: core::ffi::c_double,
    pub log_intra_error: core::ffi::c_double,
    pub log_coded_error: core::ffi::c_double,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct WeberStats {
    pub mb_wiener_variance: int64_t,
    pub src_variance: int64_t,
    pub rec_variance: int64_t,
    pub src_pix_max: int16_t,
    pub rec_pix_max: int16_t,
    pub distortion: int64_t,
    pub satd: int64_t,
    pub max_scale: core::ffi::c_double,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct MV_STATS {
    pub high_prec: core::ffi::c_int,
    pub q: core::ffi::c_int,
    pub order: core::ffi::c_int,
    pub inter_count: core::ffi::c_int,
    pub intra_count: core::ffi::c_int,
    pub default_mvs: core::ffi::c_int,
    pub mv_joint_count: [core::ffi::c_int; 4],
    pub last_bit_zero: core::ffi::c_int,
    pub last_bit_nonzero: core::ffi::c_int,
    pub total_mv_rate: core::ffi::c_int,
    pub hp_total_mv_rate: core::ffi::c_int,
    pub lp_total_mv_rate: core::ffi::c_int,
    pub horz_text: core::ffi::c_int,
    pub vert_text: core::ffi::c_int,
    pub diag_text: core::ffi::c_int,
    pub valid: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct ExtPartController {
    pub ready: core::ffi::c_int,
    pub test_mode: core::ffi::c_int,
    pub config: aom_ext_part_config_t,
    pub model: aom_ext_part_model_t,
    pub funcs: aom_ext_part_funcs_t,
}
pub type NOISE_ESTIMATE = noise_estimate;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct noise_estimate {
    pub enabled: core::ffi::c_int,
    pub level: NOISE_LEVEL,
    pub value: core::ffi::c_int,
    pub thresh: core::ffi::c_int,
    pub adapt_thresh: core::ffi::c_int,
    pub count: core::ffi::c_int,
    pub last_w: core::ffi::c_int,
    pub last_h: core::ffi::c_int,
    pub num_frames_estimate: core::ffi::c_int,
}
pub type NOISE_LEVEL = noise_level;
pub type noise_level = core::ffi::c_uint;
pub const kHigh: noise_level = 3;
pub const kMedium: noise_level = 2;
pub const kLow: noise_level = 1;
pub const kLowLow: noise_level = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct FirstPassData {
    pub mb_stats: *mut FRAME_STATS,
    pub raw_motion_err_list: *mut core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct FRAME_STATS {
    pub intra_error: int64_t,
    pub frame_avg_wavelet_energy: int64_t,
    pub coded_error: int64_t,
    pub sr_coded_error: int64_t,
    pub lt_coded_error: int64_t,
    pub mv_count: core::ffi::c_int,
    pub inter_count: core::ffi::c_int,
    pub second_ref_count: core::ffi::c_int,
    pub neutral_count: core::ffi::c_double,
    pub intra_skip_count: core::ffi::c_int,
    pub image_data_start_row: core::ffi::c_int,
    pub new_mv_count: core::ffi::c_int,
    pub sum_in_vectors: core::ffi::c_int,
    pub sum_mvr: core::ffi::c_int,
    pub sum_mvc: core::ffi::c_int,
    pub sum_mvr_abs: core::ffi::c_int,
    pub sum_mvc_abs: core::ffi::c_int,
    pub sum_mvrs: int64_t,
    pub sum_mvcs: int64_t,
    pub intra_factor: core::ffi::c_double,
    pub brightness_factor: core::ffi::c_double,
}
pub type COMPRESSOR_STAGE = uint8_t;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct SVC {
    pub spatial_layer_id: core::ffi::c_int,
    pub temporal_layer_id: core::ffi::c_int,
    pub number_spatial_layers: core::ffi::c_int,
    pub number_temporal_layers: core::ffi::c_int,
    pub prev_number_spatial_layers: core::ffi::c_int,
    pub prev_number_temporal_layers: core::ffi::c_int,
    pub use_flexible_mode: core::ffi::c_int,
    pub ksvc_fixed_mode: core::ffi::c_int,
    pub base_framerate: core::ffi::c_double,
    pub current_superframe: core::ffi::c_uint,
    pub skip_mvsearch_last: core::ffi::c_int,
    pub skip_mvsearch_gf: core::ffi::c_int,
    pub skip_mvsearch_altref: core::ffi::c_int,
    pub spatial_layer_fb: [core::ffi::c_int; 8],
    pub temporal_layer_fb: [core::ffi::c_int; 8],
    pub num_encoded_top_layer: core::ffi::c_int,
    pub first_layer_denoise: core::ffi::c_int,
    pub source_last_TL0: YV12_BUFFER_CONFIG,
    pub layer_context: *mut LAYER_CONTEXT,
    pub num_allocated_layers: core::ffi::c_int,
    pub downsample_filter_type: [InterpFilter; 4],
    pub downsample_filter_phase: [core::ffi::c_int; 4],
    pub force_zero_mode_spatial_ref: core::ffi::c_int,
    pub has_lower_quality_layer: core::ffi::c_int,
    pub framedrop_mode: AOM_SVC_FRAME_DROP_MODE,
    pub last_layer_dropped: [bool; 4],
    pub drop_spatial_layer: [bool; 4],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct LAYER_CONTEXT {
    pub rc: RATE_CONTROL,
    pub p_rc: PRIMARY_RATE_CONTROL,
    pub framerate_factor: core::ffi::c_int,
    pub layer_target_bitrate: int64_t,
    pub scaling_factor_num: core::ffi::c_int,
    pub scaling_factor_den: core::ffi::c_int,
    pub target_bandwidth: int64_t,
    pub spatial_layer_target_bandwidth: int64_t,
    pub framerate: core::ffi::c_double,
    pub avg_frame_size: core::ffi::c_int,
    pub max_q: core::ffi::c_int,
    pub min_q: core::ffi::c_int,
    pub frames_from_key_frame: core::ffi::c_int,
    pub sb_index: core::ffi::c_int,
    pub map: *mut int8_t,
    pub actual_num_seg1_blocks: core::ffi::c_int,
    pub actual_num_seg2_blocks: core::ffi::c_int,
    pub counter_encode_maxq_scene_change: core::ffi::c_int,
    pub speed: uint8_t,
    pub group_index: core::ffi::c_uchar,
    pub is_key_frame: core::ffi::c_int,
    pub max_mv_magnitude: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct PRIMARY_RATE_CONTROL {
    pub gf_group_bits: int64_t,
    pub kf_boost: core::ffi::c_int,
    pub gfu_boost: core::ffi::c_int,
    pub gfu_boost_average: core::ffi::c_int,
    pub gf_intervals: [core::ffi::c_int; 15],
    pub cur_gf_index: core::ffi::c_int,
    pub num_regions: core::ffi::c_int,
    pub regions: [REGIONS; 150],
    pub regions_offset: core::ffi::c_int,
    pub frames_till_regions_update: core::ffi::c_int,
    pub baseline_gf_interval: core::ffi::c_int,
    pub constrained_gf_group: core::ffi::c_int,
    pub this_key_frame_forced: core::ffi::c_int,
    pub next_key_frame_forced: core::ffi::c_int,
    pub starting_buffer_level: int64_t,
    pub optimal_buffer_level: int64_t,
    pub maximum_buffer_size: int64_t,
    pub arf_q: core::ffi::c_int,
    pub arf_boost_factor: float_t,
    pub base_layer_qp: core::ffi::c_int,
    pub num_stats_used_for_kf_boost: core::ffi::c_int,
    pub num_stats_used_for_gfu_boost: core::ffi::c_int,
    pub num_stats_required_for_gfu_boost: core::ffi::c_int,
    pub enable_scenecut_detection: core::ffi::c_int,
    pub use_arf_in_this_kf_group: core::ffi::c_int,
    pub ni_frames: core::ffi::c_int,
    pub tot_q: core::ffi::c_double,
    pub last_kf_qindex: core::ffi::c_int,
    pub avg_frame_qindex: [core::ffi::c_int; 4],
    pub active_best_quality: [core::ffi::c_int; 7],
    pub last_boosted_qindex: core::ffi::c_int,
    pub avg_q: core::ffi::c_double,
    pub last_q: [core::ffi::c_int; 4],
    pub rate_correction_factors: [core::ffi::c_double; 4],
    pub total_actual_bits: int64_t,
    pub total_target_bits: int64_t,
    pub buffer_level: int64_t,
    pub rate_error_estimate: core::ffi::c_int,
    pub vbr_bits_off_target: int64_t,
    pub vbr_bits_off_target_fast: int64_t,
    pub bits_off_target: int64_t,
    pub rolling_target_bits: core::ffi::c_int,
    pub rolling_actual_bits: core::ffi::c_int,
    pub q_history: [core::ffi::c_int; 1000],
}
pub type REGIONS = regions;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct regions {
    pub start: core::ffi::c_int,
    pub last: core::ffi::c_int,
    pub avg_noise_var: core::ffi::c_double,
    pub avg_cor_coeff: core::ffi::c_double,
    pub avg_sr_fr_ratio: core::ffi::c_double,
    pub avg_intra_err: core::ffi::c_double,
    pub avg_coded_err: core::ffi::c_double,
    pub type_0: REGION_TYPES,
}
pub type REGION_TYPES = region_types;
pub type region_types = core::ffi::c_uint;
pub const BLENDING_REGION: region_types = 3;
pub const SCENECUT_REGION: region_types = 2;
pub const HIGH_VAR_REGION: region_types = 1;
pub const STABLE_REGION: region_types = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct RATE_CONTROL {
    pub base_frame_target: core::ffi::c_int,
    pub this_frame_target: core::ffi::c_int,
    pub projected_frame_size: core::ffi::c_int,
    pub coefficient_size: core::ffi::c_int,
    pub sb64_target_rate: core::ffi::c_int,
    pub frames_since_golden: core::ffi::c_int,
    pub frames_till_gf_update_due: core::ffi::c_int,
    pub intervals_till_gf_calculate_due: core::ffi::c_int,
    pub min_gf_interval: core::ffi::c_int,
    pub max_gf_interval: core::ffi::c_int,
    pub static_scene_max_gf_interval: core::ffi::c_int,
    pub frames_to_key: core::ffi::c_int,
    pub frames_since_key: core::ffi::c_int,
    pub frames_to_fwd_kf: core::ffi::c_int,
    pub is_src_frame_alt_ref: core::ffi::c_int,
    pub sframe_due: core::ffi::c_int,
    pub high_source_sad: core::ffi::c_int,
    pub high_source_sad_lag: [core::ffi::c_int; 32],
    pub high_motion_content_screen_rtc: core::ffi::c_int,
    pub avg_source_sad: uint64_t,
    pub prev_avg_source_sad: uint64_t,
    pub frame_source_sad: uint64_t,
    pub frame_source_sad_lag: [uint64_t; 32],
    pub last_frame_low_source_sad: core::ffi::c_uint,
    pub frame_spatial_variance: uint64_t,
    pub static_since_last_scene_change: core::ffi::c_int,
    pub last_encoded_size_keyframe: core::ffi::c_int,
    pub last_target_size_keyframe: core::ffi::c_int,
    pub frames_since_scene_change: core::ffi::c_int,
    pub perc_spatial_flat_blocks: core::ffi::c_int,
    pub num_col_blscroll_last_tl0: core::ffi::c_int,
    pub num_row_blscroll_last_tl0: core::ffi::c_int,
    pub avg_frame_bandwidth: core::ffi::c_int,
    pub min_frame_bandwidth: core::ffi::c_int,
    pub max_frame_bandwidth: core::ffi::c_int,
    pub prev_avg_frame_bandwidth: core::ffi::c_int,
    pub ni_av_qi: core::ffi::c_int,
    pub ni_tot_qi: core::ffi::c_int,
    pub decimation_factor: core::ffi::c_int,
    pub decimation_count: core::ffi::c_int,
    pub prev_frame_is_dropped: core::ffi::c_int,
    pub drop_count_consec: core::ffi::c_int,
    pub max_consec_drop: core::ffi::c_int,
    pub force_max_q: core::ffi::c_int,
    pub postencode_drop: core::ffi::c_int,
    pub frame_number_encoded: core::ffi::c_uint,
    pub worst_quality: core::ffi::c_int,
    pub best_quality: core::ffi::c_int,
    pub rc_1_frame: core::ffi::c_int,
    pub rc_2_frame: core::ffi::c_int,
    pub q_1_frame: core::ffi::c_int,
    pub q_2_frame: core::ffi::c_int,
    pub active_worst_quality: core::ffi::c_int,
    pub avg_frame_low_motion: core::ffi::c_int,
    pub cnt_zeromv: core::ffi::c_int,
    pub percent_blocks_with_motion: core::ffi::c_int,
    pub percent_blocks_inactive: core::ffi::c_int,
    pub max_block_source_sad: uint64_t,
    pub resize_state: RESIZE_STATE,
    pub resize_avg_qp: core::ffi::c_int,
    pub resize_buffer_underflow: core::ffi::c_int,
    pub resize_count: core::ffi::c_int,
    pub rtc_external_ratectrl: core::ffi::c_int,
    pub frame_level_fast_extra_bits: core::ffi::c_int,
    pub frame_level_rate_correction_factors: [core::ffi::c_double; 4],
    pub frame_num_last_gf_refresh: core::ffi::c_int,
    pub prev_coded_width: core::ffi::c_int,
    pub prev_coded_height: core::ffi::c_int,
    pub bit_est_ratio: core::ffi::c_int,
    pub use_external_qp_one_pass: core::ffi::c_int,
}
pub type RESIZE_STATE = core::ffi::c_uint;
pub const ONE_HALF: RESIZE_STATE = 2;
pub const THREE_QUARTER: RESIZE_STATE = 1;
pub const ORIG: RESIZE_STATE = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct RefFrameDistanceInfo {
    pub ref_relative_dist: [core::ffi::c_int; 7],
    pub nearest_past_ref: int8_t,
    pub nearest_future_ref: int8_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct InterpSearchFlags {
    pub default_interp_skip_flags: core::ffi::c_int,
    pub interp_filter_search_mask: uint16_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1LrPickStruct {
    pub rusi: [*mut RestUnitSearchInfo; 3],
    pub dgd_avg: *mut int16_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct RestUnitSearchInfo {
    pub wiener: WienerInfo,
    pub sgrproj: SgrprojInfo,
    pub best_rtype: [RestorationType; 3],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct MultiThreadInfo {
    pub num_workers: core::ffi::c_int,
    pub num_mod_workers: [core::ffi::c_int; 12],
    pub workers: *mut AVxWorker,
    pub tile_thr_data: *mut EncWorkerData,
    pub row_mt_enabled: bool,
    pub pack_bs_mt_enabled: bool,
    pub enc_row_mt: AV1EncRowMultiThreadInfo,
    pub intra_mt: AV1EncAllIntraMultiThreadInfo,
    pub tpl_row_mt: AV1TplRowMultiThreadInfo,
    pub lf_row_sync: AV1LfSync,
    pub lr_row_sync: AV1LrSync,
    pub pack_bs_sync: AV1EncPackBSSync,
    pub gm_sync: AV1GlobalMotionSync,
    pub tf_sync: AV1TemporalFilterSync,
    pub cdef_sync: AV1CdefSync,
    pub cdef_worker: *mut AV1CdefWorkerData,
    pub restore_state_buf: RestoreStateBuffers,
    pub pipeline_lpf_mt_with_enc: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct RestoreStateBuffers {
    pub cdef_srcbuf: *mut uint16_t,
    pub cdef_colbuf: [*mut uint16_t; 3],
    pub rst_tmpbuf: *mut int32_t,
    pub rlbs: *mut RestorationLineBuffers,
}
pub type AV1CdefWorkerData = AV1CdefWorker;
pub type AV1CdefSync = AV1CdefSyncData;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1TemporalFilterSync {
    pub mutex_: *mut pthread_mutex_t,
    pub next_tf_row: core::ffi::c_int,
    pub tf_mt_exit: bool,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1GlobalMotionSync {
    pub job_info: GlobalMotionJobInfo,
    pub mutex_: *mut pthread_mutex_t,
    pub gm_mt_exit: bool,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct GlobalMotionJobInfo {
    pub thread_id_to_dir: [int8_t; 64],
    pub early_exit: [int8_t; 2],
    pub next_frame_to_process: [int8_t; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1EncPackBSSync {
    pub mutex_: *mut pthread_mutex_t,
    pub pack_bs_tile_order: [PackBSTileOrder; 512],
    pub next_job_idx: core::ffi::c_int,
    pub pack_bs_mt_exit: bool,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct PackBSTileOrder {
    pub abs_sum_level: uint64_t,
    pub tile_idx: uint16_t,
}
pub type AV1LrSync = AV1LrSyncData;
pub type AV1LfSync = AV1LfSyncData;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1TplRowMultiThreadInfo {
    pub tpl_mt_exit: bool,
    pub mutex_: *mut pthread_mutex_t,
    pub sync_read_ptr: Option<
        unsafe extern "C-unwind" fn(
            *mut AV1TplRowMultiThreadSync,
            core::ffi::c_int,
            core::ffi::c_int,
        ) -> (),
    >,
    pub sync_write_ptr: Option<
        unsafe extern "C-unwind" fn(
            *mut AV1TplRowMultiThreadSync,
            core::ffi::c_int,
            core::ffi::c_int,
            core::ffi::c_int,
        ) -> (),
    >,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1TplRowMultiThreadSync {
    pub mutex_: *mut pthread_mutex_t,
    pub cond_: *mut pthread_cond_t,
    pub num_finished_cols: *mut core::ffi::c_int,
    pub sync_range: core::ffi::c_int,
    pub rows: core::ffi::c_int,
    pub num_threads_working: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1EncAllIntraMultiThreadInfo {
    pub mutex_: *mut pthread_mutex_t,
    pub cond_: *mut pthread_cond_t,
    pub intra_sync_read_ptr: Option<
        unsafe extern "C-unwind" fn(
            *mut AV1EncRowMultiThreadSync,
            core::ffi::c_int,
            core::ffi::c_int,
        ) -> (),
    >,
    pub intra_sync_write_ptr: Option<
        unsafe extern "C-unwind" fn(
            *mut AV1EncRowMultiThreadSync,
            core::ffi::c_int,
            core::ffi::c_int,
            core::ffi::c_int,
        ) -> (),
    >,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1EncRowMultiThreadSync {
    pub mutex_: *mut pthread_mutex_t,
    pub cond_: *mut pthread_cond_t,
    pub num_finished_cols: *mut core::ffi::c_int,
    pub sync_range: core::ffi::c_int,
    pub intrabc_extra_top_right_sb_delay: core::ffi::c_int,
    pub rows: core::ffi::c_int,
    pub next_mi_row: core::ffi::c_int,
    pub num_threads_working: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1EncRowMultiThreadInfo {
    pub allocated_tile_rows: core::ffi::c_int,
    pub allocated_tile_cols: core::ffi::c_int,
    pub allocated_rows: core::ffi::c_int,
    pub allocated_cols: core::ffi::c_int,
    pub thread_id_to_tile_id: [core::ffi::c_int; 64],
    pub num_tile_cols_done: *mut core::ffi::c_int,
    pub allocated_sb_rows: core::ffi::c_int,
    pub row_mt_exit: bool,
    pub firstpass_mt_exit: bool,
    pub mb_wiener_mt_exit: bool,
    pub mutex_: *mut pthread_mutex_t,
    pub cond_: *mut pthread_cond_t,
    pub sync_read_ptr: Option<
        unsafe extern "C-unwind" fn(
            *mut AV1EncRowMultiThreadSync,
            core::ffi::c_int,
            core::ffi::c_int,
        ) -> (),
    >,
    pub sync_write_ptr: Option<
        unsafe extern "C-unwind" fn(
            *mut AV1EncRowMultiThreadSync,
            core::ffi::c_int,
            core::ffi::c_int,
            core::ffi::c_int,
        ) -> (),
    >,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct EncWorkerData {
    pub cpi: *mut AV1_COMP,
    pub td: *mut ThreadData,
    pub original_td: *mut ThreadData,
    pub error_info: aom_internal_error_info,
    pub lf_sync: *mut AV1LfSync,
    pub lf_data: *mut LFWorkerData,
    pub start: core::ffi::c_int,
    pub thread_id: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct ThreadData {
    pub mb: MACROBLOCK,
    pub mv_costs_alloc: *mut MvCosts,
    pub dv_costs_alloc: *mut IntraBCMVCosts,
    pub rd_counts: RD_COUNTS,
    pub counts: *mut FRAME_COUNTS,
    pub shared_coeff_buf: PC_TREE_SHARED_BUFFERS,
    pub sms_tree: *mut SIMPLE_MOTION_DATA_TREE,
    pub sms_root: *mut SIMPLE_MOTION_DATA_TREE,
    pub hash_value_buffer: [*mut uint32_t; 2],
    pub obmc_buffer: OBMCBuffer,
    pub palette_buffer: *mut PALETTE_BUFFER,
    pub comp_rd_buffer: CompoundTypeRdBuffers,
    pub tmp_conv_dst: *mut CONV_BUF_TYPE,
    pub abs_sum_level: uint64_t,
    pub tmp_pred_bufs: [*mut uint8_t; 2],
    pub upsample_pred: *mut uint8_t,
    pub wiener_tmp_pred_buf: *mut uint8_t,
    pub intrabc_used: core::ffi::c_int,
    pub deltaq_used: core::ffi::c_int,
    pub coefficient_size: core::ffi::c_int,
    pub max_mv_magnitude: core::ffi::c_int,
    pub interp_filter_selected: [core::ffi::c_int; 4],
    pub tctx: *mut FRAME_CONTEXT,
    pub vt64x64: *mut VP64x64,
    pub num_64x64_blocks: int32_t,
    pub firstpass_ctx: *mut PICK_MODE_CONTEXT,
    pub tf_data: TemporalFilterData,
    pub tpl_tmp_buffers: TplBuffers,
    pub tpl_txfm_stats: TplTxfmStats,
    pub gm_data: GlobalMotionData,
    pub pixel_gradient_info: *mut PixelLevelGradientInfo,
    pub src_var_info_of_4x4_sub_blocks: *mut Block4x4VarInfo,
    pub pc_root: *mut PC_TREE,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct PC_TREE {
    pub partitioning: PARTITION_TYPE,
    pub block_size: BLOCK_SIZE,
    pub none: *mut PICK_MODE_CONTEXT,
    pub horizontal: [*mut PICK_MODE_CONTEXT; 2],
    pub vertical: [*mut PICK_MODE_CONTEXT; 2],
    pub horizontala: [*mut PICK_MODE_CONTEXT; 3],
    pub horizontalb: [*mut PICK_MODE_CONTEXT; 3],
    pub verticala: [*mut PICK_MODE_CONTEXT; 3],
    pub verticalb: [*mut PICK_MODE_CONTEXT; 3],
    pub horizontal4: [*mut PICK_MODE_CONTEXT; 4],
    pub vertical4: [*mut PICK_MODE_CONTEXT; 4],
    pub split: [*mut PC_TREE; 4],
    pub index: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct PICK_MODE_CONTEXT {
    pub mic: MB_MODE_INFO,
    pub mbmi_ext_best: MB_MODE_INFO_EXT_FRAME,
    pub color_index_map: [*mut uint8_t; 2],
    pub coeff: [*mut tran_low_t; 3],
    pub qcoeff: [*mut tran_low_t; 3],
    pub dqcoeff: [*mut tran_low_t; 3],
    pub eobs: [*mut uint16_t; 3],
    pub txb_entropy_ctx: [*mut uint8_t; 3],
    pub tx_type_map: *mut uint8_t,
    pub num_4x4_blk: core::ffi::c_int,
    pub skippable: core::ffi::c_int,
    pub rd_stats: RD_STATS,
    pub rd_mode_is_ready: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct GlobalMotionData {
    pub motion_models: [MotionModel; 1],
    pub segment_map: *mut uint8_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct TplTxfmStats {
    pub ready: core::ffi::c_int,
    pub abs_coeff_sum: [core::ffi::c_double; 256],
    pub abs_coeff_mean: [core::ffi::c_double; 256],
    pub txfm_block_count: core::ffi::c_int,
    pub coeff_num: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct TplBuffers {
    pub predictor8: *mut uint8_t,
    pub src_diff: *mut int16_t,
    pub coeff: *mut tran_low_t,
    pub qcoeff: *mut tran_low_t,
    pub dqcoeff: *mut tran_low_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct TemporalFilterData {
    pub diff: FRAME_DIFF,
    pub tmp_mbmi: *mut MB_MODE_INFO,
    pub accum: *mut uint32_t,
    pub count: *mut uint16_t,
    pub pred: *mut uint8_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct FRAME_DIFF {
    pub sum: int64_t,
    pub sse: int64_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct VP64x64 {
    pub part_variances: VPVariance,
    pub split: [VP32x32; 4],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct VP32x32 {
    pub part_variances: VPVariance,
    pub split: [VP16x16; 4],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct VP16x16 {
    pub part_variances: VPVariance,
    pub split: [VP8x8; 4],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct VP8x8 {
    pub part_variances: VPVariance,
    pub split: [VP4x4; 4],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct VP4x4 {
    pub part_variances: VPVariance,
    pub split: [VPartVar; 4],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct VPartVar {
    pub sum_square_error: uint32_t,
    pub sum_error: int32_t,
    pub log2_count: core::ffi::c_int,
    pub variance: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct VPVariance {
    pub none: VPartVar,
    pub horz: [VPartVar; 2],
    pub vert: [VPartVar; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct SIMPLE_MOTION_DATA_TREE {
    pub block_size: BLOCK_SIZE,
    pub partitioning: PARTITION_TYPE,
    pub split: [*mut SIMPLE_MOTION_DATA_TREE; 4],
    pub start_mvs: [FULLPEL_MV; 8],
    pub sms_none_feat: [core::ffi::c_uint; 2],
    pub sms_rect_feat: [core::ffi::c_uint; 8],
    pub sms_none_valid: core::ffi::c_int,
    pub sms_rect_valid: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct PC_TREE_SHARED_BUFFERS {
    pub coeff_buf: [*mut tran_low_t; 3],
    pub qcoeff_buf: [*mut tran_low_t; 3],
    pub dqcoeff_buf: [*mut tran_low_t; 3],
}
pub type MACROBLOCK = macroblock;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct FrameProbInfo {
    pub obmc_probs: [[core::ffi::c_int; 22]; 7],
    pub warped_probs: [core::ffi::c_int; 7],
    pub tx_type_probs: [[[core::ffi::c_int; 16]; 19]; 7],
    pub switchable_interp_probs: [[[core::ffi::c_int; 3]; 16]; 7],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct VarBasedPartitionInfo {
    pub thresholds: [int64_t; 5],
    pub threshold_minmax: int64_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct TokenInfo {
    pub tokens_allocated: core::ffi::c_uint,
    pub tile_tok: [[*mut TokenExtra; 64]; 64],
    pub tplist: [[*mut TokenList; 64]; 64],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct TokenList {
    pub start: *mut TokenExtra,
    pub count: core::ffi::c_uint,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct TokenExtra {
    pub token_reserved_color_ctx: [u8; 1],
}
impl TokenExtra {
    #[inline(always)]
    pub fn token(&self) -> uint8_t {
        self.token_reserved_color_ctx[0] & 0x07
    }
    #[inline(always)]
    pub fn set_token(&mut self, val: uint8_t) {
        self.token_reserved_color_ctx[0] = (self.token_reserved_color_ctx[0] & !0x07) | (val & 0x07);
    }
    #[inline(always)]
    pub fn reserved(&self) -> uint8_t {
        (self.token_reserved_color_ctx[0] >> 3) & 0x01
    }
    #[inline(always)]
    pub fn set_reserved(&mut self, val: uint8_t) {
        self.token_reserved_color_ctx[0] = (self.token_reserved_color_ctx[0] & !(0x01 << 3)) | ((val & 0x01) << 3);
    }
    #[inline(always)]
    pub fn color_ctx(&self) -> int8_t {
        (self.token_reserved_color_ctx[0] as int8_t) >> 4
    }
    #[inline(always)]
    pub fn set_color_ctx(&mut self, val: int8_t) {
        self.token_reserved_color_ctx[0] = (self.token_reserved_color_ctx[0] & !(0x0f << 4)) | (((val as u8) & 0x0f) << 4);
    }
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct TileDataEnc {
    pub tile_info: TileInfo,
    pub __aom_align_tctx: [crate::platform::Align16; 0],
    pub tctx: FRAME_CONTEXT,
    pub row_ctx: *mut FRAME_CONTEXT,
    pub abs_sum_level: uint64_t,
    pub allow_update_cdf: uint8_t,
    pub inter_mode_rd_models: [InterModeRdModel; 22],
    pub row_mt_sync: AV1EncRowMultiThreadSync,
    pub firstpass_top_mv: MV,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct ResizePendingParams {
    pub width: core::ffi::c_int,
    pub height: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct FRAME_INDEX_SET {
    pub show_frame_count: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct FRAME_INFO {
    pub frame_width: core::ffi::c_int,
    pub frame_height: core::ffi::c_int,
    pub mi_rows: core::ffi::c_int,
    pub mi_cols: core::ffi::c_int,
    pub mb_rows: core::ffi::c_int,
    pub mb_cols: core::ffi::c_int,
    pub num_mbs: core::ffi::c_int,
    pub bit_depth: aom_bit_depth_t,
    pub subsampling_x: core::ffi::c_int,
    pub subsampling_y: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct ActiveMap {
    pub enabled: core::ffi::c_int,
    pub update: core::ffi::c_int,
    pub map: *mut core::ffi::c_uchar,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct CYCLIC_REFRESH {
    pub percent_refresh: core::ffi::c_int,
    pub percent_refresh_adjustment: core::ffi::c_int,
    pub max_qdelta_perc: core::ffi::c_int,
    pub sb_index: core::ffi::c_int,
    pub last_sb_index: core::ffi::c_int,
    pub time_for_refresh: core::ffi::c_int,
    pub target_num_seg_blocks: core::ffi::c_int,
    pub actual_num_seg1_blocks: core::ffi::c_int,
    pub actual_num_seg2_blocks: core::ffi::c_int,
    pub rdmult: core::ffi::c_int,
    pub map: *mut int8_t,
    pub thresh_rate_sb: int64_t,
    pub thresh_dist_sb: int64_t,
    pub motion_thresh: int16_t,
    pub rate_ratio_qdelta: core::ffi::c_double,
    pub rate_ratio_qdelta_adjustment: core::ffi::c_double,
    pub rate_boost_fac: core::ffi::c_int,
    pub qindex_delta: [core::ffi::c_int; 3],
    pub apply_cyclic_refresh: core::ffi::c_int,
    pub skip_over4x4: core::ffi::c_int,
    pub counter_encode_maxq_scene_change: core::ffi::c_int,
    pub use_block_sad_scene_det: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct EncSegmentationInfo {
    pub map: *mut uint8_t,
    pub has_lossless_segment: bool,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct MotionVectorSearchParams {
    pub max_mv_magnitude: core::ffi::c_int,
    pub mv_step_param: core::ffi::c_int,
    pub find_fractional_mv_step: Option<fractional_mv_step_fp>,
    pub search_site_cfg: [[search_site_config; 6]; 3],
}
pub type fractional_mv_step_fp = unsafe extern "C-unwind" fn(
    *mut MACROBLOCKD,
    *const AV1_COMMON,
    *const SUBPEL_MOTION_SEARCH_PARAMS,
    MV,
    *const FULLPEL_MV_STATS,
    *mut MV,
    *mut core::ffi::c_int,
    *mut core::ffi::c_uint,
    *mut int_mv,
) -> core::ffi::c_int;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct FULLPEL_MV_STATS {
    pub err_cost: core::ffi::c_int,
    pub distortion: core::ffi::c_uint,
    pub sse: core::ffi::c_uint,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct SUBPEL_MOTION_SEARCH_PARAMS {
    pub allow_hp: core::ffi::c_int,
    pub cost_list: *const core::ffi::c_int,
    pub forced_stop: SUBPEL_FORCE_STOP,
    pub iters_per_step: core::ffi::c_int,
    pub mv_limits: SubpelMvLimits,
    pub mv_cost_params: MV_COST_PARAMS,
    pub var_params: SUBPEL_SEARCH_VAR_PARAMS,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct SUBPEL_SEARCH_VAR_PARAMS {
    pub vfp: *const aom_variance_fn_ptr_t,
    pub subpel_search_type: SUBPEL_SEARCH_TYPE,
    pub ms_buffers: MSBuffers,
    pub w: core::ffi::c_int,
    pub h: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct MSBuffers {
    pub ref_0: *const buf_2d,
    pub src: *const buf_2d,
    pub second_pred: *const uint8_t,
    pub mask: *const uint8_t,
    pub mask_stride: core::ffi::c_int,
    pub inv_mask: core::ffi::c_int,
    pub wsrc: *const int32_t,
    pub obmc_mask: *const int32_t,
}
pub type aom_variance_fn_ptr_t = aom_variance_vtable;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct MV_COST_PARAMS {
    pub ref_mv: *const MV,
    pub full_ref_mv: FULLPEL_MV,
    pub mv_cost_type: MV_COST_TYPE,
    pub mvjcost: *const core::ffi::c_int,
    pub mvcost: [*const core::ffi::c_int; 2],
    pub error_per_bit: core::ffi::c_int,
    pub sad_per_bit: core::ffi::c_int,
}
pub type MV_COST_TYPE = uint8_t;
pub type SUBPEL_FORCE_STOP = uint8_t;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct SPEED_FEATURES {
    pub hl_sf: HIGH_LEVEL_SPEED_FEATURES,
    pub fp_sf: FIRST_PASS_SPEED_FEATURES,
    pub tpl_sf: TPL_SPEED_FEATURES,
    pub gm_sf: GLOBAL_MOTION_SPEED_FEATURES,
    pub part_sf: PARTITION_SPEED_FEATURES,
    pub mv_sf: MV_SPEED_FEATURES,
    pub inter_sf: INTER_MODE_SPEED_FEATURES,
    pub interp_sf: INTERP_FILTER_SPEED_FEATURES,
    pub intra_sf: INTRA_MODE_SPEED_FEATURES,
    pub tx_sf: TX_SPEED_FEATURES,
    pub rd_sf: RD_CALC_SPEED_FEATURES,
    pub winner_mode_sf: WINNER_MODE_SPEED_FEATURES,
    pub lpf_sf: LOOP_FILTER_SPEED_FEATURES,
    pub rt_sf: REAL_TIME_SPEED_FEATURES,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct REAL_TIME_SPEED_FEATURES {
    pub check_intra_pred_nonrd: core::ffi::c_int,
    pub skip_intra_pred: core::ffi::c_int,
    pub estimate_motion_for_var_based_partition: core::ffi::c_int,
    pub nonrd_check_partition_merge_mode: core::ffi::c_int,
    pub nonrd_check_partition_split: core::ffi::c_int,
    pub mode_search_skip_flags: core::ffi::c_uint,
    pub nonrd_prune_ref_frame_search: core::ffi::c_int,
    pub use_nonrd_pick_mode: core::ffi::c_int,
    pub discount_color_cost: core::ffi::c_int,
    pub use_nonrd_altref_frame: core::ffi::c_int,
    pub use_comp_ref_nonrd: core::ffi::c_int,
    pub ref_frame_comp_nonrd: [core::ffi::c_int; 3],
    pub use_real_time_ref_set: core::ffi::c_int,
    pub short_circuit_low_temp_var: core::ffi::c_int,
    pub reuse_inter_pred_nonrd: core::ffi::c_int,
    pub num_inter_modes_for_tx_search: core::ffi::c_int,
    pub use_nonrd_filter_search: core::ffi::c_int,
    pub use_simple_rd_model: core::ffi::c_int,
    pub hybrid_intra_pickmode: core::ffi::c_int,
    pub prune_palette_search_nonrd: core::ffi::c_int,
    pub source_metrics_sb_nonrd: core::ffi::c_int,
    pub overshoot_detection_cbr: OVERSHOOT_DETECTION_CBR,
    pub check_scene_detection: core::ffi::c_int,
    pub rc_adjust_keyframe: core::ffi::c_int,
    pub rc_compute_spatial_var_sc_kf: core::ffi::c_int,
    pub prefer_large_partition_blocks: core::ffi::c_int,
    pub use_temporal_noise_estimate: core::ffi::c_int,
    pub fullpel_search_step_param: core::ffi::c_int,
    pub intra_y_mode_bsize_mask_nrd: [core::ffi::c_int; 16],
    pub prune_hv_pred_modes_using_src_sad: bool,
    pub nonrd_aggressive_skip: core::ffi::c_int,
    pub skip_cdef_sb: core::ffi::c_int,
    pub selective_cdf_update: core::ffi::c_int,
    pub rt_use_intrabc: core::ffi::c_int,
    pub rt_prune_intrabc_nonrd: core::ffi::c_int,
    pub rt_intrabc_miss_mode: core::ffi::c_int,
    pub force_only_last_ref: core::ffi::c_int,
    pub force_large_partition_blocks_intra: core::ffi::c_int,
    pub use_fast_fixed_part: core::ffi::c_int,
    pub increase_source_sad_thresh: core::ffi::c_int,
    pub skip_tx_no_split_var_based_partition: core::ffi::c_int,
    pub skip_newmv_mode_based_on_sse: core::ffi::c_int,
    pub gf_length_lvl: core::ffi::c_int,
    pub prune_inter_modes_with_golden_ref: core::ffi::c_int,
    pub prune_inter_modes_wrt_gf_arf_based_on_sad: core::ffi::c_int,
    pub prune_inter_modes_using_temp_var: core::ffi::c_int,
    pub reduce_mv_pel_precision_highmotion: core::ffi::c_int,
    pub reduce_mv_pel_precision_lowcomplex: core::ffi::c_int,
    pub prune_intra_mode_based_on_mv_range: BLOCK_SIZE,
    pub var_part_split_threshold_shift: core::ffi::c_int,
    pub var_part_based_on_qidx: core::ffi::c_int,
    pub gf_refresh_based_on_qp: core::ffi::c_int,
    pub use_rtc_tf: core::ffi::c_int,
    pub use_idtx_nonrd: core::ffi::c_int,
    pub prune_idtx_nonrd: core::ffi::c_int,
    pub dct_only_palette_nonrd: core::ffi::c_int,
    pub skip_lf_screen: core::ffi::c_int,
    pub thresh_active_maps_skip_lf_cdef: core::ffi::c_int,
    pub part_early_exit_zeromv: core::ffi::c_int,
    pub sse_early_term_inter_search: INTER_SEARCH_EARLY_TERM_IDX,
    pub sad_based_adp_altref_lag: core::ffi::c_int,
    pub partition_direct_merging: core::ffi::c_int,
    pub tx_size_level_based_on_qstep: core::ffi::c_int,
    pub vbp_prune_16x16_split_using_min_max_sub_blk_var: bool,
    pub screen_content_cdef_filter_qindex_thresh: core::ffi::c_int,
    pub prune_compoundmode_with_singlecompound_var: bool,
    pub frame_level_mode_cost_update: bool,
    pub prune_h_pred_using_best_mode_so_far: bool,
    pub enable_intra_mode_pruning_using_neighbors: bool,
    pub prune_intra_mode_using_best_sad_so_far: bool,
    pub check_only_zero_zeromv_on_large_blocks: bool,
    pub disable_cdf_update_non_reference_frame: bool,
    pub prune_compoundmode_with_singlemode_var: bool,
    pub skip_compound_based_on_var: bool,
    pub set_zeromv_skip_based_on_source_sad: core::ffi::c_int,
    pub use_adaptive_subpel_search: bool,
    pub enable_ref_short_signaling: bool,
    pub check_globalmv_on_single_ref: bool,
    pub increase_color_thresh_palette: bool,
    pub higher_thresh_scene_detection: core::ffi::c_int,
    pub skip_newmv_flat_blocks_screen: core::ffi::c_int,
    pub skip_encoding_non_reference_slide_change: core::ffi::c_int,
    pub rc_faster_convergence_static: core::ffi::c_int,
    pub skip_newmv_mode_sad_screen: core::ffi::c_int,
}
pub type INTER_SEARCH_EARLY_TERM_IDX = core::ffi::c_uint;
pub const EARLY_TERM_INDICES: INTER_SEARCH_EARLY_TERM_IDX = 5;
pub const EARLY_TERM_IDX_4: INTER_SEARCH_EARLY_TERM_IDX = 4;
pub const EARLY_TERM_IDX_3: INTER_SEARCH_EARLY_TERM_IDX = 3;
pub const EARLY_TERM_IDX_2: INTER_SEARCH_EARLY_TERM_IDX = 2;
pub const EARLY_TERM_IDX_1: INTER_SEARCH_EARLY_TERM_IDX = 1;
pub const EARLY_TERM_DISABLED: INTER_SEARCH_EARLY_TERM_IDX = 0;
pub type OVERSHOOT_DETECTION_CBR = uint8_t;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct LOOP_FILTER_SPEED_FEATURES {
    pub lpf_pick: LPF_PICK_METHOD,
    pub use_coarse_filter_level_search: core::ffi::c_int,
    pub adaptive_luma_loop_filter_skip: core::ffi::c_int,
    pub skip_loop_filter_using_filt_error: core::ffi::c_int,
    pub cdef_pick_method: CDEF_PICK_METHOD,
    pub zero_low_cdef_strengths: bool,
    pub adaptive_cdef_mode: core::ffi::c_int,
    pub dual_sgr_penalty_level: core::ffi::c_int,
    pub switchable_lr_with_bias_level: core::ffi::c_int,
    pub enable_sgr_ep_pruning: core::ffi::c_int,
    pub disable_loop_restoration_chroma: core::ffi::c_int,
    pub disable_loop_restoration_luma: core::ffi::c_int,
    pub min_lr_unit_size: core::ffi::c_int,
    pub max_lr_unit_size: core::ffi::c_int,
    pub prune_wiener_based_on_src_var: core::ffi::c_int,
    pub prune_sgr_based_on_wiener: core::ffi::c_int,
    pub reduce_wiener_window_size: core::ffi::c_int,
    pub disable_wiener_filter: bool,
    pub disable_sgr_filter: bool,
    pub disable_wiener_coeff_refine_search: bool,
    pub use_downsampled_wiener_stats: core::ffi::c_int,
}
pub type CDEF_PICK_METHOD = core::ffi::c_uint;
pub const CDEF_PICK_METHODS: CDEF_PICK_METHOD = 7;
pub const CDEF_PICK_FROM_Q: CDEF_PICK_METHOD = 6;
pub const CDEF_FAST_SEARCH_LVL5: CDEF_PICK_METHOD = 5;
pub const CDEF_FAST_SEARCH_LVL4: CDEF_PICK_METHOD = 4;
pub const CDEF_FAST_SEARCH_LVL3: CDEF_PICK_METHOD = 3;
pub const CDEF_FAST_SEARCH_LVL2: CDEF_PICK_METHOD = 2;
pub const CDEF_FAST_SEARCH_LVL1: CDEF_PICK_METHOD = 1;
pub const CDEF_FULL_SEARCH: CDEF_PICK_METHOD = 0;
pub type LPF_PICK_METHOD = uint8_t;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct WINNER_MODE_SPEED_FEATURES {
    pub enable_winner_mode_for_coeff_opt: core::ffi::c_int,
    pub enable_winner_mode_for_tx_size_srch: core::ffi::c_int,
    pub tx_size_search_level: core::ffi::c_int,
    pub enable_winner_mode_for_use_tx_domain_dist: core::ffi::c_int,
    pub multi_winner_mode_type: MULTI_WINNER_MODE_TYPE,
    pub motion_mode_for_winner_cand: core::ffi::c_int,
    pub dc_blk_pred_level: core::ffi::c_int,
    pub winner_mode_ifs: core::ffi::c_int,
    pub prune_winner_mode_eval_level: core::ffi::c_int,
}
pub type MULTI_WINNER_MODE_TYPE = uint8_t;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct RD_CALC_SPEED_FEATURES {
    pub simple_model_rd_from_var: core::ffi::c_int,
    pub tx_domain_dist_level: core::ffi::c_int,
    pub tx_domain_dist_thres_level: core::ffi::c_int,
    pub optimize_coefficients: TRELLIS_OPT_TYPE,
    pub use_mb_rd_hash: core::ffi::c_int,
    pub perform_coeff_opt: core::ffi::c_int,
}
pub type TRELLIS_OPT_TYPE = uint8_t;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct TX_SPEED_FEATURES {
    pub inter_tx_size_search_init_depth_sqr: core::ffi::c_int,
    pub inter_tx_size_search_init_depth_rect: core::ffi::c_int,
    pub intra_tx_size_search_init_depth_sqr: core::ffi::c_int,
    pub intra_tx_size_search_init_depth_rect: core::ffi::c_int,
    pub tx_size_search_lgr_block: core::ffi::c_int,
    pub tx_type_search: TX_TYPE_SEARCH,
    pub txb_split_cap: core::ffi::c_int,
    pub adaptive_txb_search_level: core::ffi::c_int,
    pub model_based_prune_tx_search_level: core::ffi::c_int,
    pub refine_fast_tx_search_results: core::ffi::c_int,
    pub prune_tx_size_level: core::ffi::c_int,
    pub prune_intra_tx_depths_using_nn: bool,
    pub use_rd_based_breakout_for_intra_tx_search: bool,
    pub prune_inter_tx_split_rd_eval_lvl: core::ffi::c_int,
    pub use_chroma_trellis_rd_mult: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct TX_TYPE_SEARCH {
    pub prune_2d_txfm_mode: TX_TYPE_PRUNE_MODE,
    pub fast_intra_tx_type_search: core::ffi::c_int,
    pub fast_inter_tx_type_prob_thresh: core::ffi::c_int,
    pub use_reduced_intra_txset: core::ffi::c_int,
    pub use_skip_flag_prediction: core::ffi::c_int,
    pub ml_tx_split_thresh: core::ffi::c_int,
    pub skip_tx_search: core::ffi::c_int,
    pub prune_tx_type_using_stats: core::ffi::c_int,
    pub prune_tx_type_est_rd: core::ffi::c_int,
    pub winner_mode_tx_type_pruning: core::ffi::c_int,
}
pub type TX_TYPE_PRUNE_MODE = uint8_t;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct INTRA_MODE_SPEED_FEATURES {
    pub intra_y_mode_mask: [core::ffi::c_int; 5],
    pub intra_uv_mode_mask: [core::ffi::c_int; 5],
    pub skip_intra_in_interframe: core::ffi::c_int,
    pub intra_pruning_with_hog: core::ffi::c_int,
    pub chroma_intra_pruning_with_hog: core::ffi::c_int,
    pub disable_smooth_intra: core::ffi::c_int,
    pub prune_smooth_intra_mode_for_chroma: bool,
    pub prune_filter_intra_level: core::ffi::c_int,
    pub prune_palette_search_level: core::ffi::c_int,
    pub prune_luma_palette_size_search_level: core::ffi::c_int,
    pub prune_chroma_modes_using_luma_winner: core::ffi::c_int,
    pub dv_cost_upd_level: INTERNAL_COST_UPDATE_TYPE,
    pub cfl_search_range: core::ffi::c_int,
    pub top_intra_model_count_allowed: core::ffi::c_int,
    pub adapt_top_model_rd_count_using_neighbors: core::ffi::c_int,
    pub prune_luma_odd_delta_angles_in_intra: core::ffi::c_int,
    pub early_term_chroma_palette_size_search: core::ffi::c_int,
    pub skip_filter_intra_in_inter_frames: core::ffi::c_int,
}
pub type INTERNAL_COST_UPDATE_TYPE = core::ffi::c_uint;
pub const INTERNAL_COST_UPD_SB: INTERNAL_COST_UPDATE_TYPE = 4;
pub const INTERNAL_COST_UPD_SBROW: INTERNAL_COST_UPDATE_TYPE = 3;
pub const INTERNAL_COST_UPD_SBROW_SET: INTERNAL_COST_UPDATE_TYPE = 2;
pub const INTERNAL_COST_UPD_TILE: INTERNAL_COST_UPDATE_TYPE = 1;
pub const INTERNAL_COST_UPD_OFF: INTERNAL_COST_UPDATE_TYPE = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct INTERP_FILTER_SPEED_FEATURES {
    pub use_fast_interpolation_filter_search: core::ffi::c_int,
    pub disable_dual_filter: core::ffi::c_int,
    pub use_interp_filter: core::ffi::c_int,
    pub skip_sharp_interp_filter_search: core::ffi::c_int,
    pub cb_pred_filter_search: core::ffi::c_int,
    pub adaptive_interp_filter_search: core::ffi::c_int,
    pub skip_interp_filter_search: core::ffi::c_int,
    pub use_more_sharp_interp: core::ffi::c_int,
    pub skip_model_rd_uv: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct INTER_MODE_SPEED_FEATURES {
    pub inter_mode_rd_model_estimation: core::ffi::c_int,
    pub txfm_rd_gate_level: [core::ffi::c_int; 3],
    pub reduce_inter_modes: core::ffi::c_int,
    pub adaptive_rd_thresh: core::ffi::c_int,
    pub prune_inter_modes_if_skippable: core::ffi::c_int,
    pub selective_ref_frame: core::ffi::c_int,
    pub prune_ref_frame_for_rect_partitions: core::ffi::c_int,
    pub alt_ref_search_fp: core::ffi::c_int,
    pub prune_single_ref: core::ffi::c_int,
    pub prune_comp_ref_frames: core::ffi::c_int,
    pub skip_newmv_in_drl: core::ffi::c_int,
    pub skip_repeated_ref_mv: core::ffi::c_int,
    pub perform_best_rd_based_gating_for_chroma: core::ffi::c_int,
    pub reuse_inter_intra_mode: core::ffi::c_int,
    pub prune_comp_type_by_model_rd: core::ffi::c_int,
    pub prune_comp_type_by_comp_avg: core::ffi::c_int,
    pub prune_comp_search_by_single_result: core::ffi::c_int,
    pub prune_mode_search_simple_translation: core::ffi::c_int,
    pub prune_compound_using_single_ref: core::ffi::c_int,
    pub prune_ext_comp_using_neighbors: core::ffi::c_int,
    pub skip_ext_comp_nearmv_mode: core::ffi::c_int,
    pub prune_comp_using_best_single_mode_ref: core::ffi::c_int,
    pub prune_nearest_near_mv_using_refmv_weight: core::ffi::c_int,
    pub prune_ref_mv_idx_search: core::ffi::c_int,
    pub disable_onesided_comp: core::ffi::c_int,
    pub prune_obmc_prob_thresh: core::ffi::c_int,
    pub prune_warped_prob_thresh: core::ffi::c_int,
    pub disable_interintra_wedge_var_thresh: core::ffi::c_uint,
    pub disable_interinter_wedge_var_thresh: core::ffi::c_uint,
    pub fast_interintra_wedge_search: core::ffi::c_int,
    pub fast_wedge_sign_estimate: core::ffi::c_int,
    pub disable_interinter_wedge_newmv_search: core::ffi::c_int,
    pub use_dist_wtd_comp_flag: DIST_WTD_COMP_FLAG,
    pub mv_cost_upd_level: INTERNAL_COST_UPDATE_TYPE,
    pub coeff_cost_upd_level: INTERNAL_COST_UPDATE_TYPE,
    pub mode_cost_upd_level: INTERNAL_COST_UPDATE_TYPE,
    pub prune_inter_modes_based_on_tpl: core::ffi::c_int,
    pub prune_nearmv_using_neighbors: PRUNE_NEARMV_LEVEL,
    pub model_based_post_interp_filter_breakout: core::ffi::c_int,
    pub reuse_compound_type_decision: core::ffi::c_int,
    pub disable_masked_comp: core::ffi::c_int,
    pub enable_fast_compound_mode_search: core::ffi::c_int,
    pub reuse_mask_search_results: core::ffi::c_int,
    pub enable_fast_wedge_mask_search: core::ffi::c_int,
    pub inter_mode_txfm_breakout: core::ffi::c_int,
    pub limit_inter_mode_cands: core::ffi::c_int,
    pub limit_txfm_eval_per_mode: core::ffi::c_int,
    pub extra_prune_warped: core::ffi::c_int,
    pub skip_arf_compound: core::ffi::c_int,
    pub bias_warp_mode_rd_scale_pct: core::ffi::c_float,
    pub bias_obmc_mode_rd_scale_pct: core::ffi::c_float,
    pub bias_gm_mode_rd_scale_pct: core::ffi::c_float,
    pub skip_cmp_using_top_cmp_avg_est_rd_lvl: core::ffi::c_int,
    pub skip_interinter_wedge_search_based_on_mse: core::ffi::c_int,
    pub enable_comp_wedge_search_using_model_rd: core::ffi::c_int,
}
pub type PRUNE_NEARMV_LEVEL = uint8_t;
pub type DIST_WTD_COMP_FLAG = uint8_t;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct MV_SPEED_FEATURES {
    pub search_method: SEARCH_METHODS,
    pub use_bsize_dependent_search_method: core::ffi::c_int,
    pub auto_mv_step_size: core::ffi::c_int,
    pub subpel_search_method: SUBPEL_SEARCH_METHOD,
    pub subpel_iters_per_step: core::ffi::c_int,
    pub subpel_force_stop: SUBPEL_FORCE_STOP,
    pub simple_motion_subpel_force_stop: SUBPEL_FORCE_STOP,
    pub use_accurate_subpel_search: SUBPEL_SEARCH_TYPE,
    pub exhaustive_searches_thresh: core::ffi::c_int,
    pub mesh_patterns: [MESH_PATTERN; 4],
    pub intrabc_mesh_patterns: [MESH_PATTERN; 4],
    pub reduce_search_range: core::ffi::c_int,
    pub prune_mesh_search: PRUNE_MESH_SEARCH_LEVEL,
    pub use_fullpel_costlist: core::ffi::c_int,
    pub obmc_full_pixel_search_level: core::ffi::c_int,
    pub full_pixel_search_level: core::ffi::c_int,
    pub use_intrabc: core::ffi::c_int,
    pub prune_intrabc_candidate_block_hash_search: core::ffi::c_int,
    pub intrabc_search_level: core::ffi::c_int,
    pub hash_max_8x8_intrabc_blocks: core::ffi::c_int,
    pub use_downsampled_sad: core::ffi::c_int,
    pub disable_extensive_joint_motion_search: core::ffi::c_int,
    pub disable_second_mv: core::ffi::c_int,
    pub skip_fullpel_search_using_startmv_refmv: core::ffi::c_int,
    pub warp_search_method: WARP_SEARCH_METHOD,
    pub warp_search_iters: core::ffi::c_int,
}
pub type WARP_SEARCH_METHOD = uint8_t;
pub type PRUNE_MESH_SEARCH_LEVEL = core::ffi::c_uint;
pub const PRUNE_MESH_SEARCH_LVL_2: PRUNE_MESH_SEARCH_LEVEL = 2;
pub const PRUNE_MESH_SEARCH_LVL_1: PRUNE_MESH_SEARCH_LEVEL = 1;
pub const PRUNE_MESH_SEARCH_DISABLED: PRUNE_MESH_SEARCH_LEVEL = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct MESH_PATTERN {
    pub range: core::ffi::c_int,
    pub interval: core::ffi::c_int,
}
pub type SUBPEL_SEARCH_METHOD = uint8_t;
pub type SEARCH_METHODS = uint8_t;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct PARTITION_SPEED_FEATURES {
    pub partition_search_type: PARTITION_SEARCH_TYPE,
    pub fixed_partition_size: BLOCK_SIZE,
    pub prune_ext_partition_types_search_level: core::ffi::c_int,
    pub prune_part4_search: core::ffi::c_int,
    pub ml_prune_partition: core::ffi::c_int,
    pub ml_early_term_after_part_split_level: core::ffi::c_int,
    pub less_rectangular_check_level: core::ffi::c_int,
    pub use_square_partition_only_threshold: BLOCK_SIZE,
    pub auto_max_partition_based_on_simple_motion: MAX_PART_PRED_MODE,
    pub default_min_partition_size: BLOCK_SIZE,
    pub default_max_partition_size: BLOCK_SIZE,
    pub adjust_var_based_rd_partitioning: core::ffi::c_int,
    pub partition_search_breakout_dist_thr: int64_t,
    pub partition_search_breakout_rate_thr: core::ffi::c_int,
    pub ml_partition_search_breakout_thresh: [core::ffi::c_float; 5],
    pub ml_partition_search_breakout_model_index: core::ffi::c_int,
    pub ml_4_partition_search_level_index: core::ffi::c_int,
    pub simple_motion_search_prune_agg: core::ffi::c_int,
    pub simple_motion_search_prune_rect: core::ffi::c_int,
    pub simple_motion_search_split: core::ffi::c_int,
    pub simple_motion_search_early_term_none: core::ffi::c_int,
    pub simple_motion_search_reduce_search_steps: core::ffi::c_int,
    pub max_intra_bsize: BLOCK_SIZE,
    pub intra_cnn_based_part_prune_level: core::ffi::c_int,
    pub ext_partition_eval_thresh: BLOCK_SIZE,
    pub ext_part_eval_based_on_cur_best: core::ffi::c_int,
    pub rect_partition_eval_thresh: core::ffi::c_int,
    pub prune_ext_part_using_split_info: core::ffi::c_int,
    pub prune_rectangular_split_based_on_qidx: core::ffi::c_int,
    pub prune_rect_part_using_4x4_var_deviation: bool,
    pub prune_rect_part_using_none_pred_mode: bool,
    pub early_term_after_none_split: core::ffi::c_int,
    pub ml_predict_breakout_level: core::ffi::c_int,
    pub prune_sub_8x8_partition_level: core::ffi::c_int,
    pub simple_motion_search_rect_split: core::ffi::c_int,
    pub reuse_prev_rd_results_for_part_ab: core::ffi::c_int,
    pub reuse_best_prediction_for_part_ab: core::ffi::c_int,
    pub use_best_rd_for_pruning: core::ffi::c_int,
    pub skip_non_sq_part_based_on_none: core::ffi::c_int,
    pub disable_8x8_part_based_on_qidx: core::ffi::c_int,
    pub prune_h_or_v_4part_using_sms_info: bool,
    pub split_partition_penalty_level: core::ffi::c_int,
}
pub type MAX_PART_PRED_MODE = uint8_t;
pub type PARTITION_SEARCH_TYPE = uint8_t;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct GLOBAL_MOTION_SPEED_FEATURES {
    pub gm_search_type: GM_SEARCH_TYPE,
    pub prune_ref_frame_for_gm_search: core::ffi::c_int,
    pub prune_zero_mv_with_sse: core::ffi::c_int,
    pub disable_gm_search_based_on_stats: core::ffi::c_int,
    pub downsample_level: core::ffi::c_int,
    pub num_refinement_steps: core::ffi::c_int,
    pub gm_erroradv_tr_level: core::ffi::c_int,
}
pub type GM_SEARCH_TYPE = uint8_t;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct TPL_SPEED_FEATURES {
    pub gop_length_decision_method: core::ffi::c_int,
    pub prune_intra_modes: core::ffi::c_int,
    pub reduce_first_step_size: core::ffi::c_int,
    pub skip_alike_starting_mv: core::ffi::c_int,
    pub subpel_force_stop: SUBPEL_FORCE_STOP,
    pub search_method: SEARCH_METHODS,
    pub prune_starting_mv: core::ffi::c_int,
    pub prune_ref_frames_in_tpl: core::ffi::c_int,
    pub allow_compound_pred: core::ffi::c_int,
    pub use_y_only_rate_distortion: core::ffi::c_int,
    pub use_sad_for_mode_decision: core::ffi::c_int,
    pub reduce_num_frames: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct FIRST_PASS_SPEED_FEATURES {
    pub reduce_mv_step_param: core::ffi::c_int,
    pub skip_motion_search_threshold: core::ffi::c_int,
    pub disable_recon: core::ffi::c_int,
    pub skip_zeromv_motion_search: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct HIGH_LEVEL_SPEED_FEATURES {
    pub frame_parameter_update: core::ffi::c_int,
    pub recode_loop: RECODE_LOOP_TYPE,
    pub recode_tolerance: core::ffi::c_int,
    pub high_precision_mv_usage: MV_PREC_LOGIC,
    pub static_segmentation: core::ffi::c_int,
    pub superres_auto_search_type: SUPERRES_AUTO_SEARCH_TYPE,
    pub disable_extra_sc_testing: core::ffi::c_int,
    pub second_alt_ref_filtering: core::ffi::c_int,
    pub adjust_num_frames_for_arf_filtering: core::ffi::c_int,
    pub accurate_bit_estimate: core::ffi::c_int,
    pub weight_calc_level_in_tf: core::ffi::c_int,
    pub allow_sub_blk_me_in_tf: core::ffi::c_int,
    pub ref_frame_mvs_lvl: core::ffi::c_int,
    pub screen_detection_mode2_fast_detection: core::ffi::c_int,
    pub weighted_chroma_distortion: core::ffi::c_int,
}
pub type SUPERRES_AUTO_SEARCH_TYPE = uint8_t;
pub type MV_PREC_LOGIC = uint8_t;
pub type RECODE_LOOP_TYPE = uint8_t;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct TimeStamps {
    pub prev_ts_start: int64_t,
    pub prev_ts_end: int64_t,
    pub first_ts_start: int64_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct WinnerModeParams {
    pub coeff_opt_thresholds: [[core::ffi::c_uint; 2]; 3],
    pub tx_size_search_methods: [TX_SIZE_SEARCH_METHOD; 3],
    pub use_transform_domain_distortion: [core::ffi::c_uint; 3],
    pub tx_domain_dist_threshold: [core::ffi::c_uint; 3],
    pub skip_txfm_level: [core::ffi::c_uint; 3],
    pub predict_dc_level: [core::ffi::c_uint; 3],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct GlobalMotionInfo {
    pub search_done: bool,
    pub ref_buf: [*mut YV12_BUFFER_CONFIG; 8],
    pub num_ref_frames: [core::ffi::c_int; 2],
    pub reference_frames: [[FrameDistPair; 7]; 2],
    pub segment_map_w: core::ffi::c_int,
    pub segment_map_h: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct FrameDistPair {
    pub distance: core::ffi::c_int,
    pub frame: MV_REFERENCE_FRAME,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct CODING_CONTEXT {
    pub lf: loopfilter,
    pub cdef_info: CdefInfo,
    pub copy_buffer: YV12_BUFFER_CONFIG,
    pub rc: RATE_CONTROL,
    pub mv_stats: MV_STATS,
    pub frame_number: core::ffi::c_uint,
    pub frame_index_set: FRAME_INDEX_SET,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct RD_OPT {
    pub thresh_mult: [core::ffi::c_int; 169],
    pub threshes: [[[core::ffi::c_int; 169]; 22]; 8],
    pub RDMULT: core::ffi::c_int,
    pub r0: core::ffi::c_double,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct ExternalFlags {
    pub ref_frame_flags: core::ffi::c_int,
    pub refresh_frame: ExtRefreshFrameFlagsInfo,
    pub refresh_frame_context: bool,
    pub refresh_frame_context_pending: bool,
    pub use_ref_frame_mvs: bool,
    pub use_error_resilient: bool,
    pub use_s_frame: bool,
    pub use_primary_ref_none: bool,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct ExtRefreshFrameFlagsInfo {
    pub last_frame: bool,
    pub golden_frame: bool,
    pub bwd_ref_frame: bool,
    pub alt2_ref_frame: bool,
    pub alt_ref_frame: bool,
    pub update_pending: bool,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct RefreshFrameInfo {
    pub golden_frame: bool,
    pub bwd_ref_frame: bool,
    pub alt_ref_frame: bool,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct ForceIntegerMVInfo {
    pub cs_rate_array: [core::ffi::c_double; 32],
    pub rate_index: core::ffi::c_int,
    pub rate_size: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct CdefSearchCtx {
    pub ref_0: *const YV12_BUFFER_CONFIG,
    pub mi_params: *mut CommonModeInfoParams,
    pub plane: [macroblockd_plane; 3],
    pub copy_fn: copy_fn_t,
    pub compute_cdef_dist_fn: compute_cdef_dist_t,
    pub total_strengths: core::ffi::c_int,
    pub coeff_shift: core::ffi::c_int,
    pub damping: core::ffi::c_int,
    pub pick_method: core::ffi::c_int,
    pub num_planes: core::ffi::c_int,
    pub mi_wide_l2: [core::ffi::c_int; 3],
    pub mi_high_l2: [core::ffi::c_int; 3],
    pub xdec: [core::ffi::c_int; 3],
    pub ydec: [core::ffi::c_int; 3],
    pub bsize: [core::ffi::c_int; 3],
    pub nvfb: core::ffi::c_int,
    pub nhfb: core::ffi::c_int,
    pub mse: [*mut [uint64_t; 64]; 2],
    pub sb_index: *mut core::ffi::c_int,
    pub sb_count: core::ffi::c_int,
    pub use_highbitdepth: bool,
}
pub type compute_cdef_dist_t = Option<
    unsafe extern "C-unwind" fn(
        *mut core::ffi::c_void,
        core::ffi::c_int,
        *mut uint16_t,
        *mut cdef_list,
        core::ffi::c_int,
        BLOCK_SIZE,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
    ) -> uint64_t,
>;
pub type copy_fn_t = Option<
    unsafe extern "C-unwind" fn(
        *mut uint16_t,
        core::ffi::c_int,
        *const uint8_t,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
        core::ffi::c_int,
    ) -> (),
>;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct TemporalFilterCtx {
    pub frames: [*mut YV12_BUFFER_CONFIG; 48],
    pub num_frames: core::ffi::c_int,
    pub output_frame: *mut YV12_BUFFER_CONFIG,
    pub filter_frame_idx: core::ffi::c_int,
    pub compute_frame_diff: core::ffi::c_int,
    pub sf: scale_factors,
    pub noise_levels: [core::ffi::c_double; 3],
    pub num_pels: core::ffi::c_int,
    pub mb_rows: core::ffi::c_int,
    pub mb_cols: core::ffi::c_int,
    pub is_highbitdepth: core::ffi::c_int,
    pub q_factor: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1EncoderConfig {
    pub input_cfg: InputCfg,
    pub frm_dim_cfg: FrameDimensionCfg,
    pub algo_cfg: AlgoCfg,
    pub kf_cfg: KeyFrameCfg,
    pub rc_cfg: RateControlCfg,
    pub q_cfg: QuantizationCfg,
    pub resize_cfg: ResizeCfg,
    pub superres_cfg: SuperResCfg,
    pub twopass_stats_in: aom_fixed_buf_t,
    pub tool_cfg: ToolCfg,
    pub gf_cfg: GFConfig,
    pub tile_cfg: TileConfig,
    pub tune_cfg: TuneCfg,
    pub color_cfg: ColorCfg,
    pub dec_model_cfg: DecoderModelCfg,
    pub ref_frm_cfg: RefFrameCfg,
    pub unit_test_cfg: UnitTestCfg,
    pub motion_mode_cfg: MotionModeCfg,
    pub intra_mode_cfg: IntraModeCfg,
    pub txfm_cfg: TxfmSizeTypeCfg,
    pub comp_type_cfg: CompoundTypeCfg,
    pub part_cfg: PartitionCfg,
    pub cost_upd_freq: CostUpdateFreq,
    pub noise_level: core::ffi::c_float,
    pub noise_block_size: core::ffi::c_int,
    pub enable_dnl_denoising: core::ffi::c_int,
    pub tier_mask: core::ffi::c_uint,
    pub border_in_pixels: core::ffi::c_int,
    pub max_threads: core::ffi::c_int,
    pub speed: core::ffi::c_int,
    pub enable_low_complexity_decode: core::ffi::c_uint,
    pub target_seq_level_idx: [AV1_LEVEL; 32],
    pub profile: BITSTREAM_PROFILE,
    pub pass: aom_enc_pass,
    pub passes: core::ffi::c_int,
    pub two_pass_output: *const core::ffi::c_char,
    pub second_pass_log: *const core::ffi::c_char,
    pub mode: MODE,
    pub row_mt: bool,
    pub fp_mt: bool,
    pub use_highbitdepth: bool,
    pub save_as_annexb: bool,
    pub partition_info_path: *const core::ffi::c_char,
    pub enable_rate_guide_deltaq: core::ffi::c_uint,
    pub rate_distribution_info: *const core::ffi::c_char,
    pub strict_level_conformance: core::ffi::c_int,
    pub kf_max_pyr_height: core::ffi::c_int,
    pub sb_qp_sweep: core::ffi::c_int,
}
pub type MODE = uint8_t;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct CostUpdateFreq {
    pub coeff: COST_UPDATE_TYPE,
    pub mode: COST_UPDATE_TYPE,
    pub mv: COST_UPDATE_TYPE,
    pub dv: COST_UPDATE_TYPE,
}
pub type COST_UPDATE_TYPE = core::ffi::c_uint;
pub const NUM_COST_UPDATE_TYPES: COST_UPDATE_TYPE = 4;
pub const COST_UPD_OFF: COST_UPDATE_TYPE = 3;
pub const COST_UPD_TILE: COST_UPDATE_TYPE = 2;
pub const COST_UPD_SBROW: COST_UPDATE_TYPE = 1;
pub const COST_UPD_SB: COST_UPDATE_TYPE = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct PartitionCfg {
    pub enable_rect_partitions: bool,
    pub enable_ab_partitions: bool,
    pub enable_1to4_partitions: bool,
    pub min_partition_size: BLOCK_SIZE,
    pub max_partition_size: BLOCK_SIZE,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct CompoundTypeCfg {
    pub enable_dist_wtd_comp: bool,
    pub enable_masked_comp: bool,
    pub enable_smooth_interintra: bool,
    pub enable_diff_wtd_comp: bool,
    pub enable_interinter_wedge: bool,
    pub enable_interintra_wedge: bool,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct TxfmSizeTypeCfg {
    pub enable_tx64: bool,
    pub enable_flip_idtx: bool,
    pub enable_rect_tx: bool,
    pub reduced_tx_type_set: bool,
    pub use_intra_dct_only: bool,
    pub use_inter_dct_only: bool,
    pub use_intra_default_tx_only: bool,
    pub enable_tx_size_search: bool,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct IntraModeCfg {
    pub enable_intra_edge_filter: bool,
    pub enable_filter_intra: bool,
    pub enable_smooth_intra: bool,
    pub enable_paeth_intra: bool,
    pub enable_cfl_intra: bool,
    pub enable_directional_intra: bool,
    pub enable_diagonal_intra: bool,
    pub enable_angle_delta: bool,
    pub auto_intra_tools_off: bool,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct MotionModeCfg {
    pub enable_warped_motion: bool,
    pub allow_warped_motion: bool,
    pub enable_obmc: bool,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct UnitTestCfg {
    pub motion_vector_unit_test: core::ffi::c_uint,
    pub sb_multipass_unit_test: core::ffi::c_uint,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct RefFrameCfg {
    pub max_reference_frames: core::ffi::c_uint,
    pub enable_reduced_reference_set: bool,
    pub enable_onesided_comp: bool,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct DecoderModelCfg {
    pub timing_info: aom_timing_info_t,
    pub num_units_in_decoding_tick: uint32_t,
    pub decoder_model_info_present_flag: bool,
    pub display_model_info_present_flag: bool,
    pub timing_info_present: bool,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct ColorCfg {
    pub color_primaries: aom_color_primaries_t,
    pub transfer_characteristics: aom_transfer_characteristics_t,
    pub matrix_coefficients: aom_matrix_coefficients_t,
    pub chroma_sample_position: aom_chroma_sample_position_t,
    pub color_range: aom_color_range_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct TuneCfg {
    pub vmaf_model_path: *const core::ffi::c_char,
    pub film_grain_table_filename: *const core::ffi::c_char,
    pub tuning: aom_tune_metric,
    pub content: aom_tune_content,
    pub film_grain_test_vector: core::ffi::c_int,
    pub dist_metric: aom_dist_metric,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct TileConfig {
    pub num_tile_groups: core::ffi::c_uint,
    pub mtu: core::ffi::c_uint,
    pub tile_columns: core::ffi::c_int,
    pub tile_rows: core::ffi::c_int,
    pub tile_width_count: core::ffi::c_int,
    pub tile_height_count: core::ffi::c_int,
    pub tile_widths: [core::ffi::c_int; 64],
    pub tile_heights: [core::ffi::c_int; 64],
    pub enable_large_scale_tile: bool,
    pub enable_single_tile_decoding: bool,
    pub enable_ext_tile_debug: bool,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct GFConfig {
    pub lag_in_frames: core::ffi::c_int,
    pub min_gf_interval: core::ffi::c_int,
    pub max_gf_interval: core::ffi::c_int,
    pub gf_min_pyr_height: core::ffi::c_int,
    pub gf_max_pyr_height: core::ffi::c_int,
    pub enable_auto_arf: bool,
    pub enable_auto_brf: bool,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct ToolCfg {
    pub bit_depth: aom_bit_depth_t,
    pub superblock_size: aom_superblock_size_t,
    pub enable_deltalf_mode: bool,
    pub cdef_control: CDEF_CONTROL,
    pub enable_restoration: bool,
    pub force_video_mode: bool,
    pub error_resilient_mode: bool,
    pub frame_parallel_decoding_mode: bool,
    pub enable_monochrome: bool,
    pub full_still_picture_hdr: bool,
    pub enable_dual_filter: bool,
    pub enable_order_hint: bool,
    pub ref_frame_mvs_present: bool,
    pub enable_ref_frame_mvs: bool,
    pub enable_interintra_comp: bool,
    pub enable_global_motion: bool,
    pub enable_palette: bool,
}
pub type CDEF_CONTROL = core::ffi::c_uint;
pub const CDEF_ADAPTIVE: CDEF_CONTROL = 3;
pub const CDEF_REFERENCE: CDEF_CONTROL = 2;
pub const CDEF_ALL: CDEF_CONTROL = 1;
pub const CDEF_NONE: CDEF_CONTROL = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct SuperResCfg {
    pub superres_qthresh: core::ffi::c_int,
    pub superres_kf_qthresh: core::ffi::c_int,
    pub superres_scale_denominator: uint8_t,
    pub superres_kf_scale_denominator: uint8_t,
    pub superres_mode: aom_superres_mode,
    pub enable_superres: bool,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct ResizeCfg {
    pub resize_mode: RESIZE_MODE,
    pub resize_scale_denominator: uint8_t,
    pub resize_kf_scale_denominator: uint8_t,
}
pub type RESIZE_MODE = uint8_t;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct QuantizationCfg {
    pub use_fixed_qp_offsets: core::ffi::c_int,
    pub qm_minlevel: core::ffi::c_int,
    pub qm_maxlevel: core::ffi::c_int,
    pub quant_b_adapt: core::ffi::c_int,
    pub aq_mode: AQ_MODE,
    pub deltaq_mode: DELTAQ_MODE,
    pub deltaq_strength: core::ffi::c_uint,
    pub enable_chroma_deltaq: bool,
    pub enable_hdr_deltaq: bool,
    pub using_qm: bool,
}
pub type DELTAQ_MODE = uint8_t;
pub type AQ_MODE = uint8_t;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct RateControlCfg {
    pub starting_buffer_level_ms: int64_t,
    pub optimal_buffer_level_ms: int64_t,
    pub maximum_buffer_size_ms: int64_t,
    pub target_bandwidth: int64_t,
    pub vbr_corpus_complexity_lap: core::ffi::c_uint,
    pub max_intra_bitrate_pct: core::ffi::c_uint,
    pub max_inter_bitrate_pct: core::ffi::c_uint,
    pub gf_cbr_boost_pct: core::ffi::c_uint,
    pub min_cr: core::ffi::c_uint,
    pub drop_frames_water_mark: core::ffi::c_int,
    pub under_shoot_pct: core::ffi::c_int,
    pub over_shoot_pct: core::ffi::c_int,
    pub worst_allowed_q: core::ffi::c_int,
    pub best_allowed_q: core::ffi::c_int,
    pub cq_level: core::ffi::c_int,
    pub mode: aom_rc_mode,
    pub vbrbias: core::ffi::c_int,
    pub vbrmin_section: core::ffi::c_int,
    pub vbrmax_section: core::ffi::c_int,
    pub max_consec_drop_ms: core::ffi::c_int,
    pub force_max_q: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct KeyFrameCfg {
    pub key_freq_min: core::ffi::c_int,
    pub key_freq_max: core::ffi::c_int,
    pub enable_keyframe_filtering: core::ffi::c_int,
    pub sframe_dist: core::ffi::c_int,
    pub sframe_mode: core::ffi::c_int,
    pub auto_key: bool,
    pub fwd_kf_dist: core::ffi::c_int,
    pub fwd_kf_enabled: bool,
    pub enable_sframe: bool,
    pub enable_intrabc: bool,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AlgoCfg {
    pub sharpness: core::ffi::c_int,
    pub enable_adaptive_sharpness: bool,
    pub disable_trellis_quant: core::ffi::c_int,
    pub arnr_max_frames: core::ffi::c_int,
    pub arnr_strength: core::ffi::c_int,
    pub cdf_update_mode: uint8_t,
    pub enable_tpl_model: bool,
    pub enable_overlay: bool,
    pub loopfilter_control: LOOPFILTER_CONTROL,
    pub skip_postproc_filtering: bool,
    pub mode_ref_delta_enabled: core::ffi::c_int,
    pub screen_detection_mode: aom_screen_detection_mode,
}
pub type LOOPFILTER_CONTROL = core::ffi::c_uint;
pub const LOOPFILTER_SELECTIVELY: LOOPFILTER_CONTROL = 3;
pub const LOOPFILTER_REFERENCE: LOOPFILTER_CONTROL = 2;
pub const LOOPFILTER_ALL: LOOPFILTER_CONTROL = 1;
pub const LOOPFILTER_NONE: LOOPFILTER_CONTROL = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct FrameDimensionCfg {
    pub width: core::ffi::c_int,
    pub height: core::ffi::c_int,
    pub forced_max_frame_width: core::ffi::c_int,
    pub forced_max_frame_height: core::ffi::c_int,
    pub render_width: core::ffi::c_int,
    pub render_height: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct InputCfg {
    pub init_framerate: core::ffi::c_double,
    pub input_bit_depth: core::ffi::c_uint,
    pub limit: core::ffi::c_uint,
    pub chroma_subsampling_x: core::ffi::c_uint,
    pub chroma_subsampling_y: core::ffi::c_uint,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct CoeffBufferPool {
    pub tcoeff: *mut tran_low_t,
    pub eobs: *mut uint16_t,
    pub entropy_ctx: *mut uint8_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct MBMIExtFrameBufferInfo {
    pub frame_base: *mut MB_MODE_INFO_EXT_FRAME,
    pub alloc_size: core::ffi::c_int,
    pub stride: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct EncQuantDequantParams {
    pub quants: QUANTS,
    pub dequants: Dequants,
    pub prev_deltaq_params: DeltaQuantParams,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct DeltaQuantParams {
    pub y_dc_delta_q: core::ffi::c_int,
    pub u_dc_delta_q: core::ffi::c_int,
    pub u_ac_delta_q: core::ffi::c_int,
    pub v_dc_delta_q: core::ffi::c_int,
    pub v_ac_delta_q: core::ffi::c_int,
    pub sharpness: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dequants {
    pub __aom_align_y_dequant_QTX: [crate::platform::Align16; 0],

    pub y_dequant_QTX: [[int16_t; 8]; 256],
    pub __aom_align_u_dequant_QTX: [crate::platform::Align16; 0],
    pub u_dequant_QTX: [[int16_t; 8]; 256],
    pub __aom_align_v_dequant_QTX: [crate::platform::Align16; 0],
    pub v_dequant_QTX: [[int16_t; 8]; 256],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct QUANTS {
    pub __aom_align_y_quant: [crate::platform::Align16; 0],

    pub y_quant: [[int16_t; 8]; 256],
    pub __aom_align_y_quant_shift: [crate::platform::Align16; 0],
    pub y_quant_shift: [[int16_t; 8]; 256],
    pub __aom_align_y_zbin: [crate::platform::Align16; 0],
    pub y_zbin: [[int16_t; 8]; 256],
    pub __aom_align_y_round: [crate::platform::Align16; 0],
    pub y_round: [[int16_t; 8]; 256],
    pub __aom_align_y_quant_fp: [crate::platform::Align16; 0],
    pub y_quant_fp: [[int16_t; 8]; 256],
    pub __aom_align_u_quant_fp: [crate::platform::Align16; 0],
    pub u_quant_fp: [[int16_t; 8]; 256],
    pub __aom_align_v_quant_fp: [crate::platform::Align16; 0],
    pub v_quant_fp: [[int16_t; 8]; 256],
    pub __aom_align_y_round_fp: [crate::platform::Align16; 0],
    pub y_round_fp: [[int16_t; 8]; 256],
    pub __aom_align_u_round_fp: [crate::platform::Align16; 0],
    pub u_round_fp: [[int16_t; 8]; 256],
    pub __aom_align_v_round_fp: [crate::platform::Align16; 0],
    pub v_round_fp: [[int16_t; 8]; 256],
    pub __aom_align_u_quant: [crate::platform::Align16; 0],
    pub u_quant: [[int16_t; 8]; 256],
    pub __aom_align_v_quant: [crate::platform::Align16; 0],
    pub v_quant: [[int16_t; 8]; 256],
    pub __aom_align_u_quant_shift: [crate::platform::Align16; 0],
    pub u_quant_shift: [[int16_t; 8]; 256],
    pub __aom_align_v_quant_shift: [crate::platform::Align16; 0],
    pub v_quant_shift: [[int16_t; 8]; 256],
    pub __aom_align_u_zbin: [crate::platform::Align16; 0],
    pub u_zbin: [[int16_t; 8]; 256],
    pub __aom_align_v_zbin: [crate::platform::Align16; 0],
    pub v_zbin: [[int16_t; 8]; 256],
    pub __aom_align_u_round: [crate::platform::Align16; 0],
    pub u_round: [[int16_t; 8]; 256],
    pub __aom_align_v_round: [crate::platform::Align16; 0],
    pub v_round: [[int16_t; 8]; 256],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1_PRIMARY {
    pub parallel_cpi: [*mut AV1_COMP; 4],
    pub parallel_frames_data: [AV1_COMP_DATA; 3],
    pub ref_frame_map_copy: [*mut RefCntBuffer; 8],
    pub ts_start_last_show_frame: int64_t,
    pub ts_end_last_show_frame: int64_t,
    pub num_fp_contexts: core::ffi::c_int,
    pub filter_level: [core::ffi::c_int; 2],
    pub filter_level_u: core::ffi::c_int,
    pub filter_level_v: core::ffi::c_int,
    pub cpi: *mut AV1_COMP,
    pub cpi_lap: *mut AV1_COMP,
    pub lookahead: *mut lookahead_ctx,
    pub seq_params_locked: core::ffi::c_int,
    pub output_pkt_list: *mut aom_codec_pkt_list,
    pub internal_altref_allowed: core::ffi::c_int,
    pub show_existing_alt_ref: core::ffi::c_int,
    pub gf_group: GF_GROUP,
    pub gf_state: GF_STATE,
    pub lap_enabled: core::ffi::c_int,
    pub level_params: AV1LevelParams,
    pub b_calculate_psnr: core::ffi::c_int,
    pub frames_left: core::ffi::c_int,
    pub twopass: TWO_PASS,
    pub p_rc: PRIMARY_RATE_CONTROL,
    pub tf_info: TEMPORAL_FILTER_INFO,
    pub seq_params: SequenceHeader,
    pub use_svc: core::ffi::c_int,
    pub buffer_removal_time_present: bool,
    pub number_temporal_layers: core::ffi::c_uint,
    pub number_spatial_layers: core::ffi::c_uint,
    pub error: aom_internal_error_info,
    pub fn_ptr: [aom_variance_fn_ptr_t; 22],
    pub tpl_sb_rdmult_scaling_factors: *mut core::ffi::c_double,
    pub tpl_data: TplParams,
    pub mv_stats: MV_STATS,
    pub fb_of_context_type: [core::ffi::c_int; 8],
    pub p_mt_info: PrimaryMultiThreadInfo,
    pub frame_probs: FrameProbInfo,
    pub valid_gm_model_found: [core::ffi::c_int; 7],
    pub rtc_ref: RTC_REF,
    pub intra_row_mt_sync: AV1EncRowMultiThreadSync,
    pub b_freeze_internal_state: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct RTC_REF {
    pub reference: [core::ffi::c_int; 7],
    pub ref_idx: [core::ffi::c_int; 7],
    pub refresh: [core::ffi::c_int; 8],
    pub set_ref_frame_config: core::ffi::c_int,
    pub non_reference_frame: core::ffi::c_int,
    pub ref_frame_comp: [core::ffi::c_int; 3],
    pub gld_idx_1layer: core::ffi::c_int,
    pub buffer_time_index: [core::ffi::c_uint; 8],
    pub buffer_spatial_layer: [core::ffi::c_uchar; 8],
    pub reference_was_previous_frame: bool,
    pub bias_recovery_frame: bool,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct PrimaryMultiThreadInfo {
    pub num_workers: core::ffi::c_int,
    pub num_mod_workers: [core::ffi::c_int; 12],
    pub workers: *mut AVxWorker,
    pub tile_thr_data: *mut EncWorkerData,
    pub cdef_worker: *mut AV1CdefWorkerData,
    pub p_workers: [*mut AVxWorker; 4],
    pub p_num_workers: core::ffi::c_int,
    pub prev_num_enc_workers: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct TplParams {
    pub ready: core::ffi::c_int,
    pub tpl_stats_block_mis_log2: uint8_t,
    pub tpl_bsize_1d: uint8_t,
    pub tpl_stats_buffer: [TplDepFrame; 105],
    pub tpl_stats_pool: [*mut TplDepStats; 48],
    pub txfm_stats_list: *mut TplTxfmStats,
    pub tpl_rec_pool: [YV12_BUFFER_CONFIG; 48],
    pub tpl_frame: *mut TplDepFrame,
    pub sf: scale_factors,
    pub frame_idx: core::ffi::c_int,
    pub src_ref_frame: [*const YV12_BUFFER_CONFIG; 7],
    pub ref_frame: [*const YV12_BUFFER_CONFIG; 7],
    pub prev_gop_arf_src: YV12_BUFFER_CONFIG,
    pub prev_gop_arf_tpl_recon: YV12_BUFFER_CONFIG,
    pub prev_gop_arf_disp_order: int64_t,
    pub tpl_mt_sync: AV1TplRowMultiThreadSync,
    pub border_in_pixels: core::ffi::c_int,
    pub r0_adjust_factor: core::ffi::c_double,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct TplDepFrame {
    pub is_valid: uint8_t,
    pub tpl_stats_ptr: *mut TplDepStats,
    pub gf_picture: *const YV12_BUFFER_CONFIG,
    pub rec_picture: *mut YV12_BUFFER_CONFIG,
    pub ref_map_index: [core::ffi::c_int; 8],
    pub stride: core::ffi::c_int,
    pub width: core::ffi::c_int,
    pub height: core::ffi::c_int,
    pub mi_rows: core::ffi::c_int,
    pub mi_cols: core::ffi::c_int,
    pub base_rdmult: core::ffi::c_int,
    pub frame_display_index: uint32_t,
    pub use_pred_sad: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct TplDepStats {
    pub srcrf_sse: int64_t,
    pub srcrf_dist: int64_t,
    pub recrf_sse: int64_t,
    pub recrf_dist: int64_t,
    pub intra_sse: int64_t,
    pub intra_dist: int64_t,
    pub cmp_recrf_dist: [int64_t; 2],
    pub mc_dep_rate: int64_t,
    pub mc_dep_dist: int64_t,
    pub pred_error: [int64_t; 7],
    pub intra_cost: int32_t,
    pub inter_cost: int32_t,
    pub srcrf_rate: int32_t,
    pub recrf_rate: int32_t,
    pub intra_rate: int32_t,
    pub cmp_recrf_rate: [int32_t; 2],
    pub mv: [int_mv; 7],
    pub ref_frame_index: [int8_t; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct TEMPORAL_FILTER_INFO {
    pub is_temporal_filter_on: core::ffi::c_int,
    pub tf_buf: [YV12_BUFFER_CONFIG; 2],
    pub tf_buf_second_arf: YV12_BUFFER_CONFIG,
    pub frame_diff: [FRAME_DIFF; 2],
    pub tf_buf_gf_index: [core::ffi::c_int; 2],
    pub tf_buf_display_index_offset: [core::ffi::c_int; 2],
    pub tf_buf_valid: [core::ffi::c_int; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct TWO_PASS {
    pub section_intra_rating: core::ffi::c_uint,
    pub frame_stats_arr: [*mut FIRSTPASS_STATS; 49],
    pub frame_stats_next_idx: core::ffi::c_int,
    pub stats_buf_ctx: *mut STATS_BUFFER_CTX,
    pub firstpass_info: FIRSTPASS_INFO,
    pub first_pass_done: core::ffi::c_int,
    pub bits_left: int64_t,
    pub modified_error_min: core::ffi::c_double,
    pub modified_error_max: core::ffi::c_double,
    pub modified_error_left: core::ffi::c_double,
    pub kf_group_bits: int64_t,
    pub kf_group_error_left: core::ffi::c_double,
    pub bpm_factor: core::ffi::c_double,
    pub rolling_arf_group_target_bits: core::ffi::c_int,
    pub rolling_arf_group_actual_bits: core::ffi::c_int,
    pub sr_update_lag: core::ffi::c_int,
    pub kf_zeromotion_pct: core::ffi::c_int,
    pub last_kfgroup_zeromotion_pct: core::ffi::c_int,
    pub extend_minq: core::ffi::c_int,
    pub extend_maxq: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct FIRSTPASS_INFO {
    pub static_stats_buf: [FIRSTPASS_STATS; 49],
    pub stats_buf: *mut FIRSTPASS_STATS,
    pub stats_buf_size: core::ffi::c_int,
    pub start_index: core::ffi::c_int,
    pub stats_count: core::ffi::c_int,
    pub cur_index: core::ffi::c_int,
    pub future_stats_count: core::ffi::c_int,
    pub past_stats_count: core::ffi::c_int,
    pub total_stats: FIRSTPASS_STATS,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct STATS_BUFFER_CTX {
    pub stats_in_start: *mut FIRSTPASS_STATS,
    pub stats_in_end: *mut FIRSTPASS_STATS,
    pub stats_in_buf_end: *mut FIRSTPASS_STATS,
    pub total_stats: *mut FIRSTPASS_STATS,
    pub total_left_stats: *mut FIRSTPASS_STATS,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1LevelParams {
    pub target_seq_level_idx: [AV1_LEVEL; 32],
    pub keep_level_stats: uint32_t,
    pub level_info: [*mut AV1LevelInfo; 32],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1LevelInfo {
    pub level_stats: AV1LevelStats,
    pub level_spec: AV1LevelSpec,
    pub frame_window_buffer: FrameWindowBuffer,
    pub decoder_models: [DECODER_MODEL; 28],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct DECODER_MODEL {
    pub status: DECODER_MODEL_STATUS,
    pub mode: DECODER_MODEL_MODE,
    pub is_low_delay_mode: bool,
    pub level: AV1_LEVEL,
    pub encoder_buffer_delay: core::ffi::c_int,
    pub decoder_buffer_delay: core::ffi::c_int,
    pub num_ticks_per_picture: core::ffi::c_int,
    pub initial_display_delay: core::ffi::c_int,
    pub decode_rate: int64_t,
    pub display_clock_tick: core::ffi::c_double,
    pub current_time: core::ffi::c_double,
    pub initial_presentation_delay: core::ffi::c_double,
    pub bit_rate: core::ffi::c_double,
    pub num_frame: core::ffi::c_int,
    pub num_decoded_frame: core::ffi::c_int,
    pub num_shown_frame: core::ffi::c_int,
    pub vbi: [core::ffi::c_int; 8],
    pub frame_buffer_pool: [FRAME_BUFFER; 10],
    pub dfg_interval_queue: DFG_INTERVAL_QUEUE,
    pub first_bit_arrival_time: core::ffi::c_double,
    pub last_bit_arrival_time: core::ffi::c_double,
    pub coded_bits: size_t,
    pub removal_time: core::ffi::c_double,
    pub presentation_time: core::ffi::c_double,
    pub decode_samples: core::ffi::c_int,
    pub display_samples: core::ffi::c_int,
    pub max_display_rate: core::ffi::c_double,
    pub max_decode_rate: core::ffi::c_double,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct DFG_INTERVAL_QUEUE {
    pub head: core::ffi::c_int,
    pub size: core::ffi::c_int,
    pub total_interval: core::ffi::c_double,
    pub buf: [DFG_INTERVAL; 64],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct DFG_INTERVAL {
    pub first_bit_arrival_time: core::ffi::c_double,
    pub last_bit_arrival_time: core::ffi::c_double,
    pub removal_time: core::ffi::c_double,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct FRAME_BUFFER {
    pub decoder_ref_count: core::ffi::c_int,
    pub player_ref_count: core::ffi::c_int,
    pub display_index: core::ffi::c_int,
    pub frame_type: FRAME_TYPE,
    pub presentation_time: core::ffi::c_double,
}
pub type DECODER_MODEL_MODE = uint8_t;
pub type DECODER_MODEL_STATUS = uint8_t;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct FrameWindowBuffer {
    pub buf: [FrameRecord; 256],
    pub num: core::ffi::c_int,
    pub start: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct FrameRecord {
    pub ts_start: int64_t,
    pub ts_end: int64_t,
    pub encoded_size_in_bytes: size_t,
    pub pic_size: core::ffi::c_int,
    pub frame_header_count: core::ffi::c_int,
    pub tiles: core::ffi::c_int,
    pub show_frame: core::ffi::c_int,
    pub show_existing_frame: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1LevelSpec {
    pub level: AV1_LEVEL,
    pub max_picture_size: core::ffi::c_int,
    pub max_h_size: core::ffi::c_int,
    pub max_v_size: core::ffi::c_int,
    pub max_header_rate: core::ffi::c_int,
    pub max_tile_rate: core::ffi::c_int,
    pub max_tiles: core::ffi::c_int,
    pub max_tile_cols: core::ffi::c_int,
    pub max_display_rate: int64_t,
    pub max_decode_rate: int64_t,
    pub main_mbps: core::ffi::c_double,
    pub high_mbps: core::ffi::c_double,
    pub main_cr: core::ffi::c_double,
    pub high_cr: core::ffi::c_double,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1LevelStats {
    pub max_bitrate: core::ffi::c_int,
    pub max_tile_size: core::ffi::c_int,
    pub max_superres_tile_width: core::ffi::c_int,
    pub min_cropped_tile_width: core::ffi::c_int,
    pub min_cropped_tile_height: core::ffi::c_int,
    pub tile_width_is_valid: core::ffi::c_int,
    pub min_frame_width: core::ffi::c_int,
    pub min_frame_height: core::ffi::c_int,
    pub total_compressed_size: core::ffi::c_double,
    pub total_time_encoded: core::ffi::c_double,
    pub min_cr: core::ffi::c_double,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct GF_STATE {
    pub arf_gf_boost_lst: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct GF_GROUP {
    pub update_type: [FRAME_UPDATE_TYPE; 250],
    pub arf_src_offset: [core::ffi::c_uchar; 250],
    pub cur_frame_idx: [core::ffi::c_uchar; 250],
    pub layer_depth: [core::ffi::c_int; 250],
    pub arf_boost: [core::ffi::c_int; 250],
    pub max_layer_depth: core::ffi::c_int,
    pub max_layer_depth_allowed: core::ffi::c_int,
    pub q_val: [core::ffi::c_int; 250],
    pub rdmult_val: [core::ffi::c_int; 250],
    pub bit_allocation: [core::ffi::c_int; 250],
    pub frame_type: [FRAME_TYPE; 250],
    pub refbuf_state: [REFBUF_STATE; 250],
    pub arf_index: core::ffi::c_int,
    pub size: core::ffi::c_int,
    pub src_offset: [core::ffi::c_int; 250],
    pub display_idx: [core::ffi::c_int; 250],
    pub ref_frame_list: [[int8_t; 8]; 250],
    pub update_ref_idx: [core::ffi::c_int; 250],
    pub primary_ref_idx: [core::ffi::c_int; 250],
    pub frame_parallel_level: [core::ffi::c_int; 250],
    pub is_frame_non_ref: [bool; 250],
    pub is_frame_dropped: [bool; 250],
    pub skip_frame_refresh: [[core::ffi::c_int; 8]; 250],
    pub skip_frame_as_ref: [core::ffi::c_int; 250],
    pub is_sframe_due: bool,
    pub use_ext_ref_frame_map: [core::ffi::c_int; 250],
}
pub type REFBUF_STATE = uint8_t;
pub type FRAME_UPDATE_TYPE = uint8_t;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct lookahead_ctx {
    pub max_sz: core::ffi::c_int,
    pub write_idx: core::ffi::c_int,
    pub read_ctxs: [read_ctx; 2],
    pub buf: *mut lookahead_entry,
    pub push_frame_count: core::ffi::c_int,
    pub max_pre_frames: uint8_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct lookahead_entry {
    pub img: YV12_BUFFER_CONFIG,
    pub ts_start: int64_t,
    pub ts_end: int64_t,
    pub display_idx: core::ffi::c_int,
    pub flags: aom_enc_frame_flags_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct read_ctx {
    pub sz: core::ffi::c_int,
    pub read_idx: core::ffi::c_int,
    pub pop_sz: core::ffi::c_int,
    pub valid: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1_COMP_DATA {
    pub cx_data: *mut core::ffi::c_uchar,
    pub cx_data_sz: size_t,
    pub frame_size: size_t,
    pub lib_flags: core::ffi::c_uint,
    pub ts_frame_start: int64_t,
    pub ts_frame_end: int64_t,
    pub flush: core::ffi::c_int,
    pub timestamp_ratio: *const aom_rational64_t,
    pub pop_lookahead: core::ffi::c_int,
}
pub type aom_rational64_t = aom_rational64;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_rational64 {
    pub num: int64_t,
    pub den: core::ffi::c_int,
}
pub type C2RustUnnamed_17 = core::ffi::c_uint;
pub const ALLINTRA: C2RustUnnamed_17 = 2;
pub const REALTIME: C2RustUnnamed_17 = 1;
pub const GOOD: C2RustUnnamed_17 = 0;
pub type C2RustUnnamed_18 = core::ffi::c_uint;
pub const MAX_STAGES: C2RustUnnamed_18 = 2;
pub const LAP_STAGE: C2RustUnnamed_18 = 1;
pub const ENCODE_STAGE: C2RustUnnamed_18 = 0;
pub type C2RustUnnamed_19 = core::ffi::c_uint;
pub const FRAME_UPDATE_TYPES: C2RustUnnamed_19 = 7;
pub const INTNL_ARF_UPDATE: C2RustUnnamed_19 = 6;
pub const INTNL_OVERLAY_UPDATE: C2RustUnnamed_19 = 5;
pub const OVERLAY_UPDATE: C2RustUnnamed_19 = 4;
pub const ARF_UPDATE: C2RustUnnamed_19 = 3;
pub const GF_UPDATE: C2RustUnnamed_19 = 2;
pub const LF_UPDATE: C2RustUnnamed_19 = 1;
pub const KF_UPDATE: C2RustUnnamed_19 = 0;
pub type C2RustUnnamed_20 = core::ffi::c_uint;
pub const VAR_BASED_PARTITION: C2RustUnnamed_20 = 2;
pub const FIXED_PARTITION: C2RustUnnamed_20 = 1;
pub const SEARCH_PARTITION: C2RustUnnamed_20 = 0;
pub type C2RustUnnamed_21 = core::ffi::c_uint;
pub const DELTA_Q_MODE_COUNT: C2RustUnnamed_21 = 7;
pub const DELTA_Q_VARIANCE_BOOST: C2RustUnnamed_21 = 6;
pub const DELTA_Q_HDR: C2RustUnnamed_21 = 5;
pub const DELTA_Q_USER_RATING_BASED: C2RustUnnamed_21 = 4;
pub const DELTA_Q_PERCEPTUAL_AI: C2RustUnnamed_21 = 3;
pub const DELTA_Q_PERCEPTUAL: C2RustUnnamed_21 = 2;
pub const DELTA_Q_OBJECTIVE: C2RustUnnamed_21 = 1;
pub const NO_DELTA_Q: C2RustUnnamed_21 = 0;
pub type C2RustUnnamed_22 = core::ffi::c_uint;
pub const RESIZE_MODES: C2RustUnnamed_22 = 4;
pub const RESIZE_DYNAMIC: C2RustUnnamed_22 = 3;
pub const RESIZE_RANDOM: C2RustUnnamed_22 = 2;
pub const RESIZE_FIXED: C2RustUnnamed_22 = 1;
pub const RESIZE_NONE: C2RustUnnamed_22 = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct PSNR_STATS {
    pub psnr: [core::ffi::c_double; 4],
    pub sse: [uint64_t; 4],
    pub samples: [uint32_t; 4],
    pub psnr_hbd: [core::ffi::c_double; 4],
    pub sse_hbd: [uint64_t; 4],
    pub samples_hbd: [uint32_t; 4],
}
pub const NULL: *mut core::ffi::c_void = 0 as *mut core::ffi::c_void;
pub const AOM_PLANE_Y: core::ffi::c_int = 0 as core::ffi::c_int;
#[inline]
unsafe extern "C-unwind" fn clamp(
    mut value: core::ffi::c_int,
    mut low: core::ffi::c_int,
    mut high: core::ffi::c_int,
) -> core::ffi::c_int {
    return if value < low { low } else if value > high { high } else { value };
}
pub const MAX_SB_SIZE_LOG2: core::ffi::c_int = 7 as core::ffi::c_int;
pub const MI_SIZE_LOG2: core::ffi::c_int = 2 as core::ffi::c_int;
pub const MAX_MIB_SIZE_LOG2: core::ffi::c_int = MAX_SB_SIZE_LOG2 - MI_SIZE_LOG2;
pub const MAX_MIB_SIZE: core::ffi::c_int = (1 as core::ffi::c_int) << MAX_MIB_SIZE_LOG2;
pub const AOM_BORDER_IN_PIXELS: core::ffi::c_int = 288 as core::ffi::c_int;
pub const YV12_FLAG_HIGHBITDEPTH: core::ffi::c_int = 8 as core::ffi::c_int;
static mut mi_size_wide_log2: [uint8_t; 22] = [
    0 as core::ffi::c_int as uint8_t,
    0 as core::ffi::c_int as uint8_t,
    1 as core::ffi::c_int as uint8_t,
    1 as core::ffi::c_int as uint8_t,
    1 as core::ffi::c_int as uint8_t,
    2 as core::ffi::c_int as uint8_t,
    2 as core::ffi::c_int as uint8_t,
    2 as core::ffi::c_int as uint8_t,
    3 as core::ffi::c_int as uint8_t,
    3 as core::ffi::c_int as uint8_t,
    3 as core::ffi::c_int as uint8_t,
    4 as core::ffi::c_int as uint8_t,
    4 as core::ffi::c_int as uint8_t,
    4 as core::ffi::c_int as uint8_t,
    5 as core::ffi::c_int as uint8_t,
    5 as core::ffi::c_int as uint8_t,
    0 as core::ffi::c_int as uint8_t,
    2 as core::ffi::c_int as uint8_t,
    1 as core::ffi::c_int as uint8_t,
    3 as core::ffi::c_int as uint8_t,
    2 as core::ffi::c_int as uint8_t,
    4 as core::ffi::c_int as uint8_t,
];
static mut mi_size_wide: [uint8_t; 22] = [
    1 as core::ffi::c_int as uint8_t,
    1 as core::ffi::c_int as uint8_t,
    2 as core::ffi::c_int as uint8_t,
    2 as core::ffi::c_int as uint8_t,
    2 as core::ffi::c_int as uint8_t,
    4 as core::ffi::c_int as uint8_t,
    4 as core::ffi::c_int as uint8_t,
    4 as core::ffi::c_int as uint8_t,
    8 as core::ffi::c_int as uint8_t,
    8 as core::ffi::c_int as uint8_t,
    8 as core::ffi::c_int as uint8_t,
    16 as core::ffi::c_int as uint8_t,
    16 as core::ffi::c_int as uint8_t,
    16 as core::ffi::c_int as uint8_t,
    32 as core::ffi::c_int as uint8_t,
    32 as core::ffi::c_int as uint8_t,
    1 as core::ffi::c_int as uint8_t,
    4 as core::ffi::c_int as uint8_t,
    2 as core::ffi::c_int as uint8_t,
    8 as core::ffi::c_int as uint8_t,
    4 as core::ffi::c_int as uint8_t,
    16 as core::ffi::c_int as uint8_t,
];
static mut mi_size_high: [uint8_t; 22] = [
    1 as core::ffi::c_int as uint8_t,
    2 as core::ffi::c_int as uint8_t,
    1 as core::ffi::c_int as uint8_t,
    2 as core::ffi::c_int as uint8_t,
    4 as core::ffi::c_int as uint8_t,
    2 as core::ffi::c_int as uint8_t,
    4 as core::ffi::c_int as uint8_t,
    8 as core::ffi::c_int as uint8_t,
    4 as core::ffi::c_int as uint8_t,
    8 as core::ffi::c_int as uint8_t,
    16 as core::ffi::c_int as uint8_t,
    8 as core::ffi::c_int as uint8_t,
    16 as core::ffi::c_int as uint8_t,
    32 as core::ffi::c_int as uint8_t,
    16 as core::ffi::c_int as uint8_t,
    32 as core::ffi::c_int as uint8_t,
    4 as core::ffi::c_int as uint8_t,
    1 as core::ffi::c_int as uint8_t,
    8 as core::ffi::c_int as uint8_t,
    2 as core::ffi::c_int as uint8_t,
    16 as core::ffi::c_int as uint8_t,
    4 as core::ffi::c_int as uint8_t,
];
pub const MAX_SEGMENTS: core::ffi::c_int = 8 as core::ffi::c_int;
#[inline]
unsafe extern "C-unwind" fn segfeatures_copy(
    mut dst: *mut segmentation,
    mut src: *const segmentation,
) {
    let mut i: core::ffi::c_int = 0;
    let mut j: core::ffi::c_int = 0;
    i = 0 as core::ffi::c_int;
    while i < MAX_SEGMENTS {
        (*dst).feature_mask[i as usize] = (*src).feature_mask[i as usize];
        j = 0 as core::ffi::c_int;
        while j < SEG_LVL_MAX as core::ffi::c_int {
            (*dst).feature_data[i as usize][j as usize] = (*src)
                .feature_data[i as usize][j as usize];
            j += 1;
        }
        i += 1;
    }
    (*dst).segid_preskip = (*src).segid_preskip;
    (*dst).last_active_segid = (*src).last_active_segid;
}
pub const MINQ: core::ffi::c_int = 0 as core::ffi::c_int;
pub const MAXQ: core::ffi::c_int = 255 as core::ffi::c_int;
pub const ALLOW_ALL_INTERP_FILT_MASK: core::ffi::c_int = 0x1ff as core::ffi::c_int;
#[inline]
unsafe extern "C-unwind" fn reset_interp_filter_allowed_mask(
    mut allow_interp_mask: *mut uint16_t,
    mut filt_type: DUAL_FILTER_TYPE,
) {
    let mut tmp: uint16_t = (!((1 as core::ffi::c_int) << filt_type as core::ffi::c_int)
        & 0xffff as core::ffi::c_int) as uint16_t;
    *allow_interp_mask = (*allow_interp_mask as core::ffi::c_int
        & (tmp as core::ffi::c_int & ALLOW_ALL_INTERP_FILT_MASK)) as uint16_t;
}
pub const SCALE_NUMERATOR: core::ffi::c_int = 8 as core::ffi::c_int;
pub const MAX_MB_PLANE: core::ffi::c_int = 3 as core::ffi::c_int;
pub const INVALID_IDX: core::ffi::c_int = -(1 as core::ffi::c_int);
pub const MAX_LOOP_FILTER: core::ffi::c_int = 63 as core::ffi::c_int;
pub const PRIMARY_REF_NONE: core::ffi::c_int = 7 as core::ffi::c_int;
unsafe extern "C-unwind" fn lock_buffer_pool(pool: *mut BufferPool) {
    pthread_mutex_lock(&raw mut (*pool).pool_mutex);
}
unsafe extern "C-unwind" fn unlock_buffer_pool(pool: *mut BufferPool) {
    pthread_mutex_unlock(&raw mut (*pool).pool_mutex);
}
#[inline]
unsafe extern "C-unwind" fn get_free_fb(mut cm: *mut AV1_COMMON) -> core::ffi::c_int {
    let frame_bufs: *mut RefCntBuffer = (*(*cm).buffer_pool).frame_bufs;
    let mut i: core::ffi::c_int = 0;
    lock_buffer_pool((*cm).buffer_pool);
    let num_frame_bufs: core::ffi::c_int = (*(*cm).buffer_pool).num_frame_bufs
        as core::ffi::c_int;
    i = 0 as core::ffi::c_int;
    while i < num_frame_bufs {
        if (*frame_bufs.offset(i as isize)).ref_count == 0 as core::ffi::c_int {
            break;
        }
        i += 1;
    }
    if i != num_frame_bufs {
        if (*frame_bufs.offset(i as isize)).buf.use_external_reference_buffers != 0 {
            let mut ybf: *mut YV12_BUFFER_CONFIG = &raw mut (*frame_bufs.offset(i as isize))
                .buf;
            (*ybf).c2rust_unnamed_4.c2rust_unnamed.y_buffer = (*ybf)
                .store_buf_adr[0 as core::ffi::c_int as usize];
            (*ybf).c2rust_unnamed_4.c2rust_unnamed.u_buffer = (*ybf)
                .store_buf_adr[1 as core::ffi::c_int as usize];
            (*ybf).c2rust_unnamed_4.c2rust_unnamed.v_buffer = (*ybf)
                .store_buf_adr[2 as core::ffi::c_int as usize];
            (*ybf).use_external_reference_buffers = 0 as core::ffi::c_int;
        }
        (*frame_bufs.offset(i as isize)).ref_count = 1 as core::ffi::c_int;
    } else {
        if cfg!(debug_assertions) as core::ffi::c_int != 0
            && !(0 as core::ffi::c_int != 0
                && !(b"Ran out of free frame buffers. Likely a reference leak.\0"
                    as *const u8 as *const core::ffi::c_char)
                    .is_null())
        {
            crate::platform::ferrisma_assert_fail(
                b"0 && \"Ran out of free frame buffers. Likely a reference leak.\"\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                    as *const core::ffi::c_char,
                1131 as core::ffi::c_uint,
                (::core::mem::transmute::<
                    [u8; 12],
                    [core::ffi::c_char; 12],
                >(*b"get_free_fb\0"))
                    .as_ptr(),
            );
        } else {};
        i = INVALID_IDX;
    }
    unlock_buffer_pool((*cm).buffer_pool);
    return i;
}
#[inline]
unsafe extern "C-unwind" fn assign_frame_buffer_p(
    mut lhs_ptr: *mut *mut RefCntBuffer,
    mut rhs_ptr: *mut RefCntBuffer,
) {
    let old_ptr: *mut RefCntBuffer = *lhs_ptr;
    if !old_ptr.is_null() {
        if cfg!(debug_assertions) as core::ffi::c_int != 0
            && !((*old_ptr).ref_count > 0 as core::ffi::c_int)
        {
            crate::platform::ferrisma_assert_fail(
                b"old_ptr->ref_count > 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                    as *const core::ffi::c_char,
                1166 as core::ffi::c_uint,
                (::core::mem::transmute::<
                    [u8; 22],
                    [core::ffi::c_char; 22],
                >(*b"assign_frame_buffer_p\0"))
                    .as_ptr(),
            );
        } else {};
        (*old_ptr).ref_count -= 1;
    }
    *lhs_ptr = rhs_ptr;
    (*rhs_ptr).ref_count += 1;
}
#[inline]
unsafe extern "C-unwind" fn frame_is_intra_only(cm: *const AV1_COMMON) -> core::ffi::c_int {
    return ((*cm).current_frame.frame_type as core::ffi::c_int
        == KEY_FRAME as core::ffi::c_int
        || (*cm).current_frame.frame_type as core::ffi::c_int
            == INTRA_ONLY_FRAME as core::ffi::c_int) as core::ffi::c_int;
}
#[inline]
unsafe extern "C-unwind" fn frame_is_sframe(mut cm: *const AV1_COMMON) -> core::ffi::c_int {
    return ((*cm).current_frame.frame_type as core::ffi::c_int
        == S_FRAME as core::ffi::c_int) as core::ffi::c_int;
}
#[inline]
unsafe extern "C-unwind" fn get_ref_frame_map_idx(
    cm: *const AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> core::ffi::c_int {
    return if ref_frame as core::ffi::c_int >= LAST_FRAME as core::ffi::c_int
        && ref_frame as core::ffi::c_int <= EXTREF_FRAME as core::ffi::c_int
    {
        (*cm)
            .remapped_ref_idx[(ref_frame as core::ffi::c_int
            - LAST_FRAME as core::ffi::c_int) as usize]
    } else {
        INVALID_IDX
    };
}
#[inline]
unsafe extern "C-unwind" fn get_ref_frame_buf(
    cm: *const AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> *mut RefCntBuffer {
    let map_idx: core::ffi::c_int = get_ref_frame_map_idx(cm, ref_frame)
        as core::ffi::c_int;
    return if map_idx != INVALID_IDX {
        (*cm).ref_frame_map[map_idx as usize]
    } else {
        0 as *mut RefCntBuffer
    };
}
#[inline]
unsafe extern "C-unwind" fn get_primary_ref_frame_buf(
    cm: *const AV1_COMMON,
) -> *mut RefCntBuffer {
    let primary_ref_frame: core::ffi::c_int = (*cm).features.primary_ref_frame;
    if primary_ref_frame == PRIMARY_REF_NONE {
        return 0 as *mut RefCntBuffer;
    }
    let map_idx: core::ffi::c_int = get_ref_frame_map_idx(
        cm,
        (primary_ref_frame + 1 as core::ffi::c_int) as MV_REFERENCE_FRAME,
    ) as core::ffi::c_int;
    return if map_idx != INVALID_IDX {
        (*cm).ref_frame_map[map_idx as usize]
    } else {
        0 as *mut RefCntBuffer
    };
}
#[inline]
unsafe extern "C-unwind" fn ensure_mv_buffer(
    mut buf: *mut RefCntBuffer,
    mut cm: *mut AV1_COMMON,
) {
    let buf_rows: core::ffi::c_int = (*buf).mi_rows;
    let buf_cols: core::ffi::c_int = (*buf).mi_cols;
    let mi_params: *const CommonModeInfoParams = &raw mut (*cm).mi_params;
    if ((*buf).mvs).is_null() || buf_rows != (*mi_params).mi_rows
        || buf_cols != (*mi_params).mi_cols
    {
        aom_free((*buf).mvs as *mut core::ffi::c_void);
        (*buf).mi_rows = (*mi_params).mi_rows;
        (*buf).mi_cols = (*mi_params).mi_cols;
        if cfg!(debug_assertions) as core::ffi::c_int != 0
            && (*(*cm).error).setjmp == 0
        {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                    as *const core::ffi::c_char,
                1250 as core::ffi::c_uint,
                (::core::mem::transmute::<
                    [u8; 17],
                    [core::ffi::c_char; 17],
                >(*b"ensure_mv_buffer\0"))
                    .as_ptr(),
            );
        } else {};
        (*buf).mvs = aom_calloc(
            (((*mi_params).mi_rows + 1 as core::ffi::c_int >> 1 as core::ffi::c_int)
                * ((*mi_params).mi_cols + 1 as core::ffi::c_int
                    >> 1 as core::ffi::c_int)) as size_t,
            ::core::mem::size_of::<MV_REF>() as size_t,
        ) as *mut MV_REF;
        if ((*buf).mvs).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate buf->mvs at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                        as *const core::ffi::c_char,
                    1250 as core::ffi::c_int,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate buf->mvs\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        aom_free((*buf).seg_map as *mut core::ffi::c_void);
        if cfg!(debug_assertions) as core::ffi::c_int != 0
            && (*(*cm).error).setjmp == 0
        {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                    as *const core::ffi::c_char,
                1255 as core::ffi::c_uint,
                (::core::mem::transmute::<
                    [u8; 17],
                    [core::ffi::c_char; 17],
                >(*b"ensure_mv_buffer\0"))
                    .as_ptr(),
            );
        } else {};
        (*buf).seg_map = aom_calloc(
            ((*mi_params).mi_rows * (*mi_params).mi_cols) as size_t,
            ::core::mem::size_of::<uint8_t>() as size_t,
        ) as *mut uint8_t;
        if ((*buf).seg_map).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate buf->seg_map at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                        as *const core::ffi::c_char,
                    1255 as core::ffi::c_int,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate buf->seg_map\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
    }
    let mem_size: core::ffi::c_int = ((*mi_params).mi_rows + MAX_MIB_SIZE
        >> 1 as core::ffi::c_int) * ((*mi_params).mi_stride >> 1 as core::ffi::c_int);
    if ((*cm).tpl_mvs).is_null() || (*cm).tpl_mvs_mem_size < mem_size {
        aom_free((*cm).tpl_mvs as *mut core::ffi::c_void);
        if cfg!(debug_assertions) as core::ffi::c_int != 0
            && (*(*cm).error).setjmp == 0
        {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                    as *const core::ffi::c_char,
                1264 as core::ffi::c_uint,
                (::core::mem::transmute::<
                    [u8; 17],
                    [core::ffi::c_char; 17],
                >(*b"ensure_mv_buffer\0"))
                    .as_ptr(),
            );
        } else {};
        (*cm).tpl_mvs = aom_calloc(
            mem_size as size_t,
            ::core::mem::size_of::<TPL_MV_REF>() as size_t,
        ) as *mut TPL_MV_REF;
        if ((*cm).tpl_mvs).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cm->tpl_mvs at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                        as *const core::ffi::c_char,
                    1264 as core::ffi::c_int,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cm->tpl_mvs\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        (*cm).tpl_mvs_mem_size = mem_size;
    }
}
#[inline]
unsafe extern "C-unwind" fn av1_num_planes(mut cm: *const AV1_COMMON) -> core::ffi::c_int {
    return if (*(*cm).seq_params).monochrome as core::ffi::c_int != 0 {
        1 as core::ffi::c_int
    } else {
        MAX_MB_PLANE
    };
}
#[inline]
unsafe extern "C-unwind" fn set_sb_size(
    seq_params: *mut SequenceHeader,
    mut sb_size: BLOCK_SIZE,
) {
    (*seq_params).sb_size = sb_size;
    (*seq_params).mib_size = mi_size_wide[(*seq_params).sb_size as usize]
        as core::ffi::c_int;
    (*seq_params).mib_size_log2 = mi_size_wide_log2[(*seq_params).sb_size as usize]
        as core::ffi::c_int;
}
#[inline]
unsafe extern "C-unwind" fn av1_has_optimized_scaler(
    src_width: core::ffi::c_int,
    src_height: core::ffi::c_int,
    dst_width: core::ffi::c_int,
    dst_height: core::ffi::c_int,
) -> bool {
    let mut has_optimized_scaler: bool = dst_width * 4 as core::ffi::c_int >= src_width
        && dst_height * 4 as core::ffi::c_int >= src_height
        && (dst_width <= src_width * 16 as core::ffi::c_int
            && dst_height <= src_height * 16 as core::ffi::c_int)
        && 16 as core::ffi::c_int * dst_width % src_width == 0 as core::ffi::c_int
        && 16 as core::ffi::c_int * src_width % dst_width == 0 as core::ffi::c_int
        && 16 as core::ffi::c_int * dst_height % src_height == 0 as core::ffi::c_int
        && 16 as core::ffi::c_int * src_height % dst_height == 0 as core::ffi::c_int;
    return has_optimized_scaler;
}
pub const FORCE_INT_MV_DECISION_BLOCK_SIZE: core::ffi::c_int = 8 as core::ffi::c_int;
#[inline]
unsafe extern "C-unwind" fn free_token_info(mut token_info: *mut TokenInfo) {
    aom_free(
        (*token_info)
            .tile_tok[0 as core::ffi::c_int as usize][0 as core::ffi::c_int as usize]
            as *mut core::ffi::c_void,
    );
    (*token_info)
        .tile_tok[0 as core::ffi::c_int as usize][0 as core::ffi::c_int as usize] = 0
        as *mut TokenExtra;
    aom_free(
        (*token_info)
            .tplist[0 as core::ffi::c_int as usize][0 as core::ffi::c_int as usize]
            as *mut core::ffi::c_void,
    );
    (*token_info)
        .tplist[0 as core::ffi::c_int as usize][0 as core::ffi::c_int as usize] = 0
        as *mut TokenList;
    (*token_info).tokens_allocated = 0 as core::ffi::c_uint;
}
pub const RDDIV_BITS: core::ffi::c_int = 7 as core::ffi::c_int;
#[inline]
unsafe extern "C-unwind" fn is_lossless_requested(
    rc_cfg: *const RateControlCfg,
) -> core::ffi::c_int {
    return ((*rc_cfg).best_allowed_q == 0 as core::ffi::c_int
        && (*rc_cfg).worst_allowed_q == 0 as core::ffi::c_int) as core::ffi::c_int;
}
#[inline]
unsafe extern "C-unwind" fn get_ref_frame_yv12_buf(
    cm: *const AV1_COMMON,
    mut ref_frame: MV_REFERENCE_FRAME,
) -> *const YV12_BUFFER_CONFIG {
    let buf: *const RefCntBuffer = get_ref_frame_buf(cm, ref_frame);
    return if !buf.is_null() { &(*buf).buf } else { 0 as *const YV12_BUFFER_CONFIG };
}
#[inline]
unsafe extern "C-unwind" fn alloc_frame_mvs(cm: *mut AV1_COMMON, mut buf: *mut RefCntBuffer) {
    if cfg!(debug_assertions) as core::ffi::c_int != 0 && buf.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"buf != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.h\0" as *const u8
                as *const core::ffi::c_char,
            4088 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 16],
                [core::ffi::c_char; 16],
            >(*b"alloc_frame_mvs\0"))
                .as_ptr(),
        );
    } else {};
    ensure_mv_buffer(buf, cm);
    (*buf).width = (*cm).width;
    (*buf).height = (*cm).height;
}
#[inline]
unsafe extern "C-unwind" fn is_stat_consumption_stage_twopass(
    cpi: *const AV1_COMP,
) -> core::ffi::c_int {
    return ((*cpi).oxcf.pass as core::ffi::c_uint
        >= AOM_RC_SECOND_PASS as core::ffi::c_int as core::ffi::c_uint)
        as core::ffi::c_int;
}
#[inline]
unsafe extern "C-unwind" fn is_stat_consumption_stage(
    cpi: *const AV1_COMP,
) -> core::ffi::c_int {
    return (is_stat_consumption_stage_twopass(cpi) != 0
        || (*cpi).oxcf.pass as core::ffi::c_uint
            == AOM_RC_ONE_PASS as core::ffi::c_int as core::ffi::c_uint
            && (*cpi).compressor_stage as core::ffi::c_int
                == ENCODE_STAGE as core::ffi::c_int && (*(*cpi).ppi).lap_enabled != 0
            && (*cpi).oxcf.mode as core::ffi::c_int != REALTIME as core::ffi::c_int)
        as core::ffi::c_int;
}
#[inline]
unsafe extern "C-unwind" fn has_no_stats_stage(cpi: *const AV1_COMP) -> core::ffi::c_int {
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !((*(*cpi).ppi).lap_enabled != 0
            || (*cpi).compressor_stage as core::ffi::c_int
                == ENCODE_STAGE as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(!cpi->ppi->lap_enabled, cpi->compressor_stage == ENCODE_STAGE)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.h\0" as *const u8
                as *const core::ffi::c_char,
            4176 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 19],
                [core::ffi::c_char; 19],
            >(*b"has_no_stats_stage\0"))
                .as_ptr(),
        );
    } else {};
    return ((*cpi).oxcf.pass as core::ffi::c_uint
        == AOM_RC_ONE_PASS as core::ffi::c_int as core::ffi::c_uint
        && ((*(*cpi).ppi).lap_enabled == 0
            || (*cpi).oxcf.mode as core::ffi::c_int == REALTIME as core::ffi::c_int))
        as core::ffi::c_int;
}
#[inline]
unsafe extern "C-unwind" fn is_one_pass_rt_params(
    mut cpi: *const AV1_COMP,
) -> core::ffi::c_int {
    return (has_no_stats_stage(cpi) != 0
        && (*cpi).oxcf.gf_cfg.lag_in_frames == 0 as core::ffi::c_int
        && ((*cpi).oxcf.mode as core::ffi::c_int == REALTIME as core::ffi::c_int
            || (*cpi).svc.number_spatial_layers > 1 as core::ffi::c_int))
        as core::ffi::c_int;
}
#[inline]
unsafe extern "C-unwind" fn encode_show_existing_frame(
    mut cm: *const AV1_COMMON,
) -> core::ffi::c_int {
    return ((*cm).show_existing_frame != 0
        && (!(*cm).features.error_resilient_mode
            || (*cm).current_frame.frame_type as core::ffi::c_int
                == KEY_FRAME as core::ffi::c_int)) as core::ffi::c_int;
}
static mut av1_ref_frame_flag_list: [uint8_t; 8] = [
    0 as core::ffi::c_int as uint8_t,
    AOM_LAST_FLAG as core::ffi::c_int as uint8_t,
    AOM_LAST2_FLAG as core::ffi::c_int as uint8_t,
    AOM_LAST3_FLAG as core::ffi::c_int as uint8_t,
    AOM_GOLD_FLAG as core::ffi::c_int as uint8_t,
    AOM_BWD_FLAG as core::ffi::c_int as uint8_t,
    AOM_ALT2_FLAG as core::ffi::c_int as uint8_t,
    AOM_ALT_FLAG as core::ffi::c_int as uint8_t,
];
pub const MAX_GFUBOOST_FACTOR: core::ffi::c_double = 10.0f64;
#[inline]
unsafe extern "C-unwind" fn is_frame_tpl_eligible(
    gf_group: *const GF_GROUP,
    mut index: uint8_t,
) -> core::ffi::c_int {
    let update_type: FRAME_UPDATE_TYPE = (*gf_group).update_type[index as usize];
    return (update_type as core::ffi::c_int == ARF_UPDATE as core::ffi::c_int
        || update_type as core::ffi::c_int == GF_UPDATE as core::ffi::c_int
        || update_type as core::ffi::c_int == KF_UPDATE as core::ffi::c_int)
        as core::ffi::c_int;
}
#[inline]
unsafe extern "C-unwind" fn av1_pixels_to_mi(mut pixels: core::ffi::c_int) -> core::ffi::c_int {
    return (pixels
        + (((1 as core::ffi::c_int) << 3 as core::ffi::c_int) - 1 as core::ffi::c_int)
        & !(((1 as core::ffi::c_int) << 3 as core::ffi::c_int) - 1 as core::ffi::c_int))
        >> MI_SIZE_LOG2;
}
pub const true_0: core::ffi::c_int = 1 as core::ffi::c_int;
#[inline]
unsafe extern "C-unwind" fn coded_to_superres_mi(
    mut mi_col: core::ffi::c_int,
    mut denom: core::ffi::c_int,
) -> core::ffi::c_int {
    return (mi_col * denom + SCALE_NUMERATOR / 2 as core::ffi::c_int) / SCALE_NUMERATOR;
}
pub const AM_SEGMENT_ID_INACTIVE: core::ffi::c_int = 7 as core::ffi::c_int;
#[inline]
unsafe extern "C-unwind" fn combine_prior_with_tpl_boost(
    mut min_factor: core::ffi::c_double,
    mut max_factor: core::ffi::c_double,
    mut prior_boost: core::ffi::c_int,
    mut tpl_boost: core::ffi::c_int,
    mut frames_to_key: core::ffi::c_int,
) -> core::ffi::c_int {
    let mut factor: core::ffi::c_double = sqrt(frames_to_key as core::ffi::c_double);
    let mut range: core::ffi::c_double = max_factor - min_factor;
    factor = if factor < max_factor { factor } else { max_factor };
    factor = if factor > min_factor { factor } else { min_factor };
    factor -= min_factor;
    let mut boost: core::ffi::c_int = ((factor * prior_boost as core::ffi::c_double
        + (range - factor) * tpl_boost as core::ffi::c_double) / range)
        as core::ffi::c_int;
    return boost;
}
#[inline]
unsafe extern "C-unwind" fn release_scaled_references(mut cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let refresh_golden: bool = if (*cpi).refresh_frame.golden_frame as core::ffi::c_int
        != 0
    {
        1 as core::ffi::c_int
    } else {
        0 as core::ffi::c_int
    } != 0;
    let mut release_golden: bool = true_0 != 0;
    let mut i: core::ffi::c_int = 0 as core::ffi::c_int;
    while i < INTER_REFS_PER_FRAME as core::ffi::c_int {
        let buf: *mut RefCntBuffer = (*cpi).scaled_ref_buf[i as usize];
        let golden_ref: core::ffi::c_int = (i
            == GOLDEN_FRAME as core::ffi::c_int - 1 as core::ffi::c_int)
            as core::ffi::c_int;
        if golden_ref != 0 && is_one_pass_rt_params(cpi) != 0
            && (*(*cpi).ppi).use_svc == 0 && !buf.is_null()
        {
            let ref_0: *const RefCntBuffer = get_ref_frame_buf(
                cm,
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            );
            let same_resoln: bool = (*buf)
                .buf
                .c2rust_unnamed_1
                .c2rust_unnamed
                .y_crop_width
                == (*ref_0).buf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width
                && (*buf).buf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height
                    == (*ref_0).buf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
            release_golden = refresh_golden as core::ffi::c_int != 0
                || same_resoln as core::ffi::c_int != 0;
        }
        if !buf.is_null()
            && (golden_ref == 0
                || golden_ref != 0 && release_golden as core::ffi::c_int != 0)
        {
            (*buf).ref_count -= 1;
            (*cpi).scaled_ref_buf[i as usize] = 0 as *mut RefCntBuffer;
        }
        i += 1;
    }
}
pub const false_0: core::ffi::c_int = 0 as core::ffi::c_int;
static mut film_grain_test_vectors: [aom_film_grain_t; 16] = [
    {
        let mut init = aom_film_grain_t {
            apply_grain: 1 as core::ffi::c_int,
            update_parameters: 1 as core::ffi::c_int,
            scaling_points_y: [
                [16 as core::ffi::c_int, 0 as core::ffi::c_int],
                [25 as core::ffi::c_int, 136 as core::ffi::c_int],
                [33 as core::ffi::c_int, 144 as core::ffi::c_int],
                [41 as core::ffi::c_int, 160 as core::ffi::c_int],
                [48 as core::ffi::c_int, 168 as core::ffi::c_int],
                [56 as core::ffi::c_int, 136 as core::ffi::c_int],
                [67 as core::ffi::c_int, 128 as core::ffi::c_int],
                [82 as core::ffi::c_int, 144 as core::ffi::c_int],
                [97 as core::ffi::c_int, 152 as core::ffi::c_int],
                [113 as core::ffi::c_int, 144 as core::ffi::c_int],
                [128 as core::ffi::c_int, 176 as core::ffi::c_int],
                [143 as core::ffi::c_int, 168 as core::ffi::c_int],
                [158 as core::ffi::c_int, 176 as core::ffi::c_int],
                [178 as core::ffi::c_int, 184 as core::ffi::c_int],
            ],
            num_y_points: 14 as core::ffi::c_int,
            scaling_points_cb: [
                [16 as core::ffi::c_int, 0 as core::ffi::c_int],
                [20 as core::ffi::c_int, 64 as core::ffi::c_int],
                [28 as core::ffi::c_int, 88 as core::ffi::c_int],
                [60 as core::ffi::c_int, 104 as core::ffi::c_int],
                [90 as core::ffi::c_int, 136 as core::ffi::c_int],
                [105 as core::ffi::c_int, 160 as core::ffi::c_int],
                [134 as core::ffi::c_int, 168 as core::ffi::c_int],
                [168 as core::ffi::c_int, 208 as core::ffi::c_int],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 8 as core::ffi::c_int,
            scaling_points_cr: [
                [16 as core::ffi::c_int, 0 as core::ffi::c_int],
                [28 as core::ffi::c_int, 96 as core::ffi::c_int],
                [56 as core::ffi::c_int, 80 as core::ffi::c_int],
                [66 as core::ffi::c_int, 96 as core::ffi::c_int],
                [80 as core::ffi::c_int, 104 as core::ffi::c_int],
                [108 as core::ffi::c_int, 96 as core::ffi::c_int],
                [122 as core::ffi::c_int, 112 as core::ffi::c_int],
                [137 as core::ffi::c_int, 112 as core::ffi::c_int],
                [169 as core::ffi::c_int, 176 as core::ffi::c_int],
                [0; 2],
            ],
            num_cr_points: 9 as core::ffi::c_int,
            scaling_shift: 11 as core::ffi::c_int,
            ar_coeff_lag: 2 as core::ffi::c_int,
            ar_coeffs_y: [
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                -(58 as core::ffi::c_int),
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                -(76 as core::ffi::c_int),
                100 as core::ffi::c_int,
                -(43 as core::ffi::c_int),
                0 as core::ffi::c_int,
                -(51 as core::ffi::c_int),
                82 as core::ffi::c_int,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
            ],
            ar_coeffs_cb: [
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                -(49 as core::ffi::c_int),
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                -(36 as core::ffi::c_int),
                22 as core::ffi::c_int,
                -(30 as core::ffi::c_int),
                0 as core::ffi::c_int,
                -(38 as core::ffi::c_int),
                7 as core::ffi::c_int,
                39 as core::ffi::c_int,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
            ],
            ar_coeffs_cr: [
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                -(47 as core::ffi::c_int),
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                -(31 as core::ffi::c_int),
                31 as core::ffi::c_int,
                -(25 as core::ffi::c_int),
                0 as core::ffi::c_int,
                -(32 as core::ffi::c_int),
                13 as core::ffi::c_int,
                -(100 as core::ffi::c_int),
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
            ],
            ar_coeff_shift: 8 as core::ffi::c_int,
            cb_mult: 247 as core::ffi::c_int,
            cb_luma_mult: 192 as core::ffi::c_int,
            cb_offset: 18 as core::ffi::c_int,
            cr_mult: 229 as core::ffi::c_int,
            cr_luma_mult: 192 as core::ffi::c_int,
            cr_offset: 54 as core::ffi::c_int,
            overlap_flag: 0 as core::ffi::c_int,
            clip_to_restricted_range: 1 as core::ffi::c_int,
            bit_depth: 8 as core::ffi::c_uint,
            chroma_scaling_from_luma: 0 as core::ffi::c_int,
            grain_scale_shift: 0 as core::ffi::c_int,
            random_seed: 45231 as uint16_t,
        };
        init
    },
    {
        let mut init = aom_film_grain_t {
            apply_grain: 1 as core::ffi::c_int,
            update_parameters: 1 as core::ffi::c_int,
            scaling_points_y: [
                [0 as core::ffi::c_int, 96 as core::ffi::c_int],
                [255 as core::ffi::c_int, 96 as core::ffi::c_int],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_y_points: 2 as core::ffi::c_int,
            scaling_points_cb: [
                [0 as core::ffi::c_int, 64 as core::ffi::c_int],
                [255 as core::ffi::c_int, 64 as core::ffi::c_int],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 2 as core::ffi::c_int,
            scaling_points_cr: [
                [0 as core::ffi::c_int, 64 as core::ffi::c_int],
                [255 as core::ffi::c_int, 64 as core::ffi::c_int],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cr_points: 2 as core::ffi::c_int,
            scaling_shift: 11 as core::ffi::c_int,
            ar_coeff_lag: 3 as core::ffi::c_int,
            ar_coeffs_y: [
                4 as core::ffi::c_int,
                1 as core::ffi::c_int,
                3 as core::ffi::c_int,
                0 as core::ffi::c_int,
                1 as core::ffi::c_int,
                -(3 as core::ffi::c_int),
                8 as core::ffi::c_int,
                -(3 as core::ffi::c_int),
                7 as core::ffi::c_int,
                -(23 as core::ffi::c_int),
                1 as core::ffi::c_int,
                -(25 as core::ffi::c_int),
                0 as core::ffi::c_int,
                -(10 as core::ffi::c_int),
                6 as core::ffi::c_int,
                -(17 as core::ffi::c_int),
                -(4 as core::ffi::c_int),
                53 as core::ffi::c_int,
                36 as core::ffi::c_int,
                5 as core::ffi::c_int,
                -(5 as core::ffi::c_int),
                -(17 as core::ffi::c_int),
                8 as core::ffi::c_int,
                66 as core::ffi::c_int,
            ],
            ar_coeffs_cb: [
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                127 as core::ffi::c_int,
            ],
            ar_coeffs_cr: [
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                127 as core::ffi::c_int,
            ],
            ar_coeff_shift: 7 as core::ffi::c_int,
            cb_mult: 128 as core::ffi::c_int,
            cb_luma_mult: 192 as core::ffi::c_int,
            cb_offset: 256 as core::ffi::c_int,
            cr_mult: 128 as core::ffi::c_int,
            cr_luma_mult: 192 as core::ffi::c_int,
            cr_offset: 256 as core::ffi::c_int,
            overlap_flag: 1 as core::ffi::c_int,
            clip_to_restricted_range: 0 as core::ffi::c_int,
            bit_depth: 8 as core::ffi::c_uint,
            chroma_scaling_from_luma: 0 as core::ffi::c_int,
            grain_scale_shift: 0 as core::ffi::c_int,
            random_seed: 45231 as uint16_t,
        };
        init
    },
    {
        let mut init = aom_film_grain_t {
            apply_grain: 1 as core::ffi::c_int,
            update_parameters: 1 as core::ffi::c_int,
            scaling_points_y: [
                [0 as core::ffi::c_int, 192 as core::ffi::c_int],
                [255 as core::ffi::c_int, 192 as core::ffi::c_int],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_y_points: 2 as core::ffi::c_int,
            scaling_points_cb: [
                [0 as core::ffi::c_int, 128 as core::ffi::c_int],
                [255 as core::ffi::c_int, 128 as core::ffi::c_int],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 2 as core::ffi::c_int,
            scaling_points_cr: [
                [0 as core::ffi::c_int, 128 as core::ffi::c_int],
                [255 as core::ffi::c_int, 128 as core::ffi::c_int],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cr_points: 2 as core::ffi::c_int,
            scaling_shift: 11 as core::ffi::c_int,
            ar_coeff_lag: 3 as core::ffi::c_int,
            ar_coeffs_y: [
                4 as core::ffi::c_int,
                1 as core::ffi::c_int,
                3 as core::ffi::c_int,
                0 as core::ffi::c_int,
                1 as core::ffi::c_int,
                -(3 as core::ffi::c_int),
                8 as core::ffi::c_int,
                -(3 as core::ffi::c_int),
                7 as core::ffi::c_int,
                -(23 as core::ffi::c_int),
                1 as core::ffi::c_int,
                -(25 as core::ffi::c_int),
                0 as core::ffi::c_int,
                -(10 as core::ffi::c_int),
                6 as core::ffi::c_int,
                -(17 as core::ffi::c_int),
                -(4 as core::ffi::c_int),
                53 as core::ffi::c_int,
                36 as core::ffi::c_int,
                5 as core::ffi::c_int,
                -(5 as core::ffi::c_int),
                -(17 as core::ffi::c_int),
                8 as core::ffi::c_int,
                66 as core::ffi::c_int,
            ],
            ar_coeffs_cb: [
                4 as core::ffi::c_int,
                -(7 as core::ffi::c_int),
                2 as core::ffi::c_int,
                4 as core::ffi::c_int,
                12 as core::ffi::c_int,
                -(12 as core::ffi::c_int),
                5 as core::ffi::c_int,
                -(8 as core::ffi::c_int),
                6 as core::ffi::c_int,
                8 as core::ffi::c_int,
                -(19 as core::ffi::c_int),
                -(16 as core::ffi::c_int),
                19 as core::ffi::c_int,
                -(10 as core::ffi::c_int),
                -(2 as core::ffi::c_int),
                17 as core::ffi::c_int,
                -(42 as core::ffi::c_int),
                58 as core::ffi::c_int,
                -(2 as core::ffi::c_int),
                -(13 as core::ffi::c_int),
                9 as core::ffi::c_int,
                14 as core::ffi::c_int,
                -(36 as core::ffi::c_int),
                67 as core::ffi::c_int,
                0 as core::ffi::c_int,
            ],
            ar_coeffs_cr: [
                4 as core::ffi::c_int,
                -(7 as core::ffi::c_int),
                2 as core::ffi::c_int,
                4 as core::ffi::c_int,
                12 as core::ffi::c_int,
                -(12 as core::ffi::c_int),
                5 as core::ffi::c_int,
                -(8 as core::ffi::c_int),
                6 as core::ffi::c_int,
                8 as core::ffi::c_int,
                -(19 as core::ffi::c_int),
                -(16 as core::ffi::c_int),
                19 as core::ffi::c_int,
                -(10 as core::ffi::c_int),
                -(2 as core::ffi::c_int),
                17 as core::ffi::c_int,
                -(42 as core::ffi::c_int),
                58 as core::ffi::c_int,
                -(2 as core::ffi::c_int),
                -(13 as core::ffi::c_int),
                9 as core::ffi::c_int,
                14 as core::ffi::c_int,
                -(36 as core::ffi::c_int),
                67 as core::ffi::c_int,
                0 as core::ffi::c_int,
            ],
            ar_coeff_shift: 7 as core::ffi::c_int,
            cb_mult: 128 as core::ffi::c_int,
            cb_luma_mult: 192 as core::ffi::c_int,
            cb_offset: 256 as core::ffi::c_int,
            cr_mult: 128 as core::ffi::c_int,
            cr_luma_mult: 192 as core::ffi::c_int,
            cr_offset: 256 as core::ffi::c_int,
            overlap_flag: 1 as core::ffi::c_int,
            clip_to_restricted_range: 1 as core::ffi::c_int,
            bit_depth: 8 as core::ffi::c_uint,
            chroma_scaling_from_luma: 0 as core::ffi::c_int,
            grain_scale_shift: 1 as core::ffi::c_int,
            random_seed: 45231 as uint16_t,
        };
        init
    },
    {
        let mut init = aom_film_grain_t {
            apply_grain: 1 as core::ffi::c_int,
            update_parameters: 1 as core::ffi::c_int,
            scaling_points_y: [
                [16 as core::ffi::c_int, 0 as core::ffi::c_int],
                [24 as core::ffi::c_int, 137 as core::ffi::c_int],
                [53 as core::ffi::c_int, 146 as core::ffi::c_int],
                [63 as core::ffi::c_int, 155 as core::ffi::c_int],
                [78 as core::ffi::c_int, 155 as core::ffi::c_int],
                [107 as core::ffi::c_int, 150 as core::ffi::c_int],
                [122 as core::ffi::c_int, 147 as core::ffi::c_int],
                [136 as core::ffi::c_int, 147 as core::ffi::c_int],
                [166 as core::ffi::c_int, 153 as core::ffi::c_int],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_y_points: 9 as core::ffi::c_int,
            scaling_points_cb: [
                [16 as core::ffi::c_int, 0 as core::ffi::c_int],
                [20 as core::ffi::c_int, 72 as core::ffi::c_int],
                [27 as core::ffi::c_int, 82 as core::ffi::c_int],
                [33 as core::ffi::c_int, 91 as core::ffi::c_int],
                [69 as core::ffi::c_int, 121 as core::ffi::c_int],
                [95 as core::ffi::c_int, 143 as core::ffi::c_int],
                [108 as core::ffi::c_int, 154 as core::ffi::c_int],
                [134 as core::ffi::c_int, 169 as core::ffi::c_int],
                [147 as core::ffi::c_int, 177 as core::ffi::c_int],
                [0; 2],
            ],
            num_cb_points: 9 as core::ffi::c_int,
            scaling_points_cr: [
                [16 as core::ffi::c_int, 0 as core::ffi::c_int],
                [24 as core::ffi::c_int, 95 as core::ffi::c_int],
                [54 as core::ffi::c_int, 93 as core::ffi::c_int],
                [65 as core::ffi::c_int, 94 as core::ffi::c_int],
                [79 as core::ffi::c_int, 98 as core::ffi::c_int],
                [109 as core::ffi::c_int, 107 as core::ffi::c_int],
                [124 as core::ffi::c_int, 119 as core::ffi::c_int],
                [139 as core::ffi::c_int, 136 as core::ffi::c_int],
                [169 as core::ffi::c_int, 170 as core::ffi::c_int],
                [0; 2],
            ],
            num_cr_points: 9 as core::ffi::c_int,
            scaling_shift: 11 as core::ffi::c_int,
            ar_coeff_lag: 3 as core::ffi::c_int,
            ar_coeffs_y: [
                7 as core::ffi::c_int,
                -(9 as core::ffi::c_int),
                2 as core::ffi::c_int,
                4 as core::ffi::c_int,
                7 as core::ffi::c_int,
                -(12 as core::ffi::c_int),
                7 as core::ffi::c_int,
                -(18 as core::ffi::c_int),
                18 as core::ffi::c_int,
                -(30 as core::ffi::c_int),
                -(27 as core::ffi::c_int),
                -(42 as core::ffi::c_int),
                13 as core::ffi::c_int,
                -(20 as core::ffi::c_int),
                7 as core::ffi::c_int,
                -(18 as core::ffi::c_int),
                6 as core::ffi::c_int,
                107 as core::ffi::c_int,
                55 as core::ffi::c_int,
                -(2 as core::ffi::c_int),
                -(4 as core::ffi::c_int),
                -(9 as core::ffi::c_int),
                -(22 as core::ffi::c_int),
                113 as core::ffi::c_int,
            ],
            ar_coeffs_cb: [
                -(3 as core::ffi::c_int),
                -(1 as core::ffi::c_int),
                -(4 as core::ffi::c_int),
                3 as core::ffi::c_int,
                -(6 as core::ffi::c_int),
                -(2 as core::ffi::c_int),
                3 as core::ffi::c_int,
                1 as core::ffi::c_int,
                -(4 as core::ffi::c_int),
                -(10 as core::ffi::c_int),
                -(10 as core::ffi::c_int),
                -(5 as core::ffi::c_int),
                -(5 as core::ffi::c_int),
                -(3 as core::ffi::c_int),
                -(1 as core::ffi::c_int),
                -(13 as core::ffi::c_int),
                -(28 as core::ffi::c_int),
                -(25 as core::ffi::c_int),
                -(31 as core::ffi::c_int),
                -(6 as core::ffi::c_int),
                -(4 as core::ffi::c_int),
                14 as core::ffi::c_int,
                -(64 as core::ffi::c_int),
                66 as core::ffi::c_int,
                0 as core::ffi::c_int,
            ],
            ar_coeffs_cr: [
                0 as core::ffi::c_int,
                4 as core::ffi::c_int,
                -(3 as core::ffi::c_int),
                13 as core::ffi::c_int,
                0 as core::ffi::c_int,
                1 as core::ffi::c_int,
                -(3 as core::ffi::c_int),
                0 as core::ffi::c_int,
                -(3 as core::ffi::c_int),
                -(10 as core::ffi::c_int),
                -(68 as core::ffi::c_int),
                -(4 as core::ffi::c_int),
                -(2 as core::ffi::c_int),
                -(5 as core::ffi::c_int),
                2 as core::ffi::c_int,
                -(3 as core::ffi::c_int),
                -(20 as core::ffi::c_int),
                62 as core::ffi::c_int,
                -(31 as core::ffi::c_int),
                0 as core::ffi::c_int,
                -(4 as core::ffi::c_int),
                -(1 as core::ffi::c_int),
                -(8 as core::ffi::c_int),
                -(29 as core::ffi::c_int),
                0 as core::ffi::c_int,
            ],
            ar_coeff_shift: 8 as core::ffi::c_int,
            cb_mult: 128 as core::ffi::c_int,
            cb_luma_mult: 192 as core::ffi::c_int,
            cb_offset: 256 as core::ffi::c_int,
            cr_mult: 128 as core::ffi::c_int,
            cr_luma_mult: 192 as core::ffi::c_int,
            cr_offset: 256 as core::ffi::c_int,
            overlap_flag: 1 as core::ffi::c_int,
            clip_to_restricted_range: 0 as core::ffi::c_int,
            bit_depth: 8 as core::ffi::c_uint,
            chroma_scaling_from_luma: 0 as core::ffi::c_int,
            grain_scale_shift: 0 as core::ffi::c_int,
            random_seed: 45231 as uint16_t,
        };
        init
    },
    {
        let mut init = aom_film_grain_t {
            apply_grain: 1 as core::ffi::c_int,
            update_parameters: 0 as core::ffi::c_int,
            scaling_points_y: [
                [0 as core::ffi::c_int, 64 as core::ffi::c_int],
                [255 as core::ffi::c_int, 64 as core::ffi::c_int],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_y_points: 2 as core::ffi::c_int,
            scaling_points_cb: [
                [0 as core::ffi::c_int, 96 as core::ffi::c_int],
                [32 as core::ffi::c_int, 90 as core::ffi::c_int],
                [64 as core::ffi::c_int, 83 as core::ffi::c_int],
                [96 as core::ffi::c_int, 76 as core::ffi::c_int],
                [128 as core::ffi::c_int, 68 as core::ffi::c_int],
                [159 as core::ffi::c_int, 59 as core::ffi::c_int],
                [191 as core::ffi::c_int, 48 as core::ffi::c_int],
                [223 as core::ffi::c_int, 34 as core::ffi::c_int],
                [255 as core::ffi::c_int, 0 as core::ffi::c_int],
                [0; 2],
            ],
            num_cb_points: 9 as core::ffi::c_int,
            scaling_points_cr: [
                [0 as core::ffi::c_int, 0 as core::ffi::c_int],
                [32 as core::ffi::c_int, 34 as core::ffi::c_int],
                [64 as core::ffi::c_int, 48 as core::ffi::c_int],
                [96 as core::ffi::c_int, 59 as core::ffi::c_int],
                [128 as core::ffi::c_int, 68 as core::ffi::c_int],
                [159 as core::ffi::c_int, 76 as core::ffi::c_int],
                [191 as core::ffi::c_int, 83 as core::ffi::c_int],
                [223 as core::ffi::c_int, 90 as core::ffi::c_int],
                [255 as core::ffi::c_int, 96 as core::ffi::c_int],
                [0; 2],
            ],
            num_cr_points: 9 as core::ffi::c_int,
            scaling_shift: 11 as core::ffi::c_int,
            ar_coeff_lag: 3 as core::ffi::c_int,
            ar_coeffs_y: [
                4 as core::ffi::c_int,
                1 as core::ffi::c_int,
                3 as core::ffi::c_int,
                0 as core::ffi::c_int,
                1 as core::ffi::c_int,
                -(3 as core::ffi::c_int),
                8 as core::ffi::c_int,
                -(3 as core::ffi::c_int),
                7 as core::ffi::c_int,
                -(23 as core::ffi::c_int),
                1 as core::ffi::c_int,
                -(25 as core::ffi::c_int),
                0 as core::ffi::c_int,
                -(10 as core::ffi::c_int),
                6 as core::ffi::c_int,
                -(17 as core::ffi::c_int),
                -(4 as core::ffi::c_int),
                53 as core::ffi::c_int,
                36 as core::ffi::c_int,
                5 as core::ffi::c_int,
                -(5 as core::ffi::c_int),
                -(17 as core::ffi::c_int),
                8 as core::ffi::c_int,
                66 as core::ffi::c_int,
            ],
            ar_coeffs_cb: [
                -(2 as core::ffi::c_int),
                2 as core::ffi::c_int,
                -(5 as core::ffi::c_int),
                7 as core::ffi::c_int,
                -(6 as core::ffi::c_int),
                4 as core::ffi::c_int,
                -(2 as core::ffi::c_int),
                -(1 as core::ffi::c_int),
                1 as core::ffi::c_int,
                -(2 as core::ffi::c_int),
                0 as core::ffi::c_int,
                -(2 as core::ffi::c_int),
                2 as core::ffi::c_int,
                -(3 as core::ffi::c_int),
                -(5 as core::ffi::c_int),
                13 as core::ffi::c_int,
                -(13 as core::ffi::c_int),
                6 as core::ffi::c_int,
                -(14 as core::ffi::c_int),
                8 as core::ffi::c_int,
                -(1 as core::ffi::c_int),
                18 as core::ffi::c_int,
                -(36 as core::ffi::c_int),
                58 as core::ffi::c_int,
                0 as core::ffi::c_int,
            ],
            ar_coeffs_cr: [
                -(2 as core::ffi::c_int),
                -(1 as core::ffi::c_int),
                -(3 as core::ffi::c_int),
                14 as core::ffi::c_int,
                -(4 as core::ffi::c_int),
                -(1 as core::ffi::c_int),
                -(3 as core::ffi::c_int),
                0 as core::ffi::c_int,
                -(1 as core::ffi::c_int),
                7 as core::ffi::c_int,
                -(31 as core::ffi::c_int),
                7 as core::ffi::c_int,
                2 as core::ffi::c_int,
                0 as core::ffi::c_int,
                1 as core::ffi::c_int,
                0 as core::ffi::c_int,
                -(7 as core::ffi::c_int),
                50 as core::ffi::c_int,
                -(8 as core::ffi::c_int),
                -(2 as core::ffi::c_int),
                2 as core::ffi::c_int,
                2 as core::ffi::c_int,
                2 as core::ffi::c_int,
                -(4 as core::ffi::c_int),
                0 as core::ffi::c_int,
            ],
            ar_coeff_shift: 7 as core::ffi::c_int,
            cb_mult: 128 as core::ffi::c_int,
            cb_luma_mult: 192 as core::ffi::c_int,
            cb_offset: 256 as core::ffi::c_int,
            cr_mult: 128 as core::ffi::c_int,
            cr_luma_mult: 192 as core::ffi::c_int,
            cr_offset: 256 as core::ffi::c_int,
            overlap_flag: 1 as core::ffi::c_int,
            clip_to_restricted_range: 1 as core::ffi::c_int,
            bit_depth: 8 as core::ffi::c_uint,
            chroma_scaling_from_luma: 0 as core::ffi::c_int,
            grain_scale_shift: 0 as core::ffi::c_int,
            random_seed: 1063 as uint16_t,
        };
        init
    },
    {
        let mut init = aom_film_grain_t {
            apply_grain: 1 as core::ffi::c_int,
            update_parameters: 1 as core::ffi::c_int,
            scaling_points_y: [
                [0 as core::ffi::c_int, 96 as core::ffi::c_int],
                [20 as core::ffi::c_int, 92 as core::ffi::c_int],
                [39 as core::ffi::c_int, 88 as core::ffi::c_int],
                [59 as core::ffi::c_int, 84 as core::ffi::c_int],
                [78 as core::ffi::c_int, 80 as core::ffi::c_int],
                [98 as core::ffi::c_int, 75 as core::ffi::c_int],
                [118 as core::ffi::c_int, 70 as core::ffi::c_int],
                [137 as core::ffi::c_int, 65 as core::ffi::c_int],
                [157 as core::ffi::c_int, 60 as core::ffi::c_int],
                [177 as core::ffi::c_int, 53 as core::ffi::c_int],
                [196 as core::ffi::c_int, 46 as core::ffi::c_int],
                [216 as core::ffi::c_int, 38 as core::ffi::c_int],
                [235 as core::ffi::c_int, 27 as core::ffi::c_int],
                [255 as core::ffi::c_int, 0 as core::ffi::c_int],
            ],
            num_y_points: 14 as core::ffi::c_int,
            scaling_points_cb: [
                [0 as core::ffi::c_int, 0 as core::ffi::c_int],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 0 as core::ffi::c_int,
            scaling_points_cr: [
                [0 as core::ffi::c_int, 0 as core::ffi::c_int],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cr_points: 0 as core::ffi::c_int,
            scaling_shift: 11 as core::ffi::c_int,
            ar_coeff_lag: 3 as core::ffi::c_int,
            ar_coeffs_y: [
                4 as core::ffi::c_int,
                1 as core::ffi::c_int,
                3 as core::ffi::c_int,
                0 as core::ffi::c_int,
                1 as core::ffi::c_int,
                -(3 as core::ffi::c_int),
                8 as core::ffi::c_int,
                -(3 as core::ffi::c_int),
                7 as core::ffi::c_int,
                -(23 as core::ffi::c_int),
                1 as core::ffi::c_int,
                -(25 as core::ffi::c_int),
                0 as core::ffi::c_int,
                -(10 as core::ffi::c_int),
                6 as core::ffi::c_int,
                -(17 as core::ffi::c_int),
                -(4 as core::ffi::c_int),
                53 as core::ffi::c_int,
                36 as core::ffi::c_int,
                5 as core::ffi::c_int,
                -(5 as core::ffi::c_int),
                -(17 as core::ffi::c_int),
                8 as core::ffi::c_int,
                66 as core::ffi::c_int,
            ],
            ar_coeffs_cb: [
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
            ],
            ar_coeffs_cr: [
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
            ],
            ar_coeff_shift: 7 as core::ffi::c_int,
            cb_mult: 128 as core::ffi::c_int,
            cb_luma_mult: 192 as core::ffi::c_int,
            cb_offset: 256 as core::ffi::c_int,
            cr_mult: 128 as core::ffi::c_int,
            cr_luma_mult: 192 as core::ffi::c_int,
            cr_offset: 256 as core::ffi::c_int,
            overlap_flag: 1 as core::ffi::c_int,
            clip_to_restricted_range: 1 as core::ffi::c_int,
            bit_depth: 8 as core::ffi::c_uint,
            chroma_scaling_from_luma: 0 as core::ffi::c_int,
            grain_scale_shift: 0 as core::ffi::c_int,
            random_seed: 2754 as uint16_t,
        };
        init
    },
    {
        let mut init = aom_film_grain_t {
            apply_grain: 1 as core::ffi::c_int,
            update_parameters: 1 as core::ffi::c_int,
            scaling_points_y: [
                [0 as core::ffi::c_int, 0 as core::ffi::c_int],
                [20 as core::ffi::c_int, 27 as core::ffi::c_int],
                [39 as core::ffi::c_int, 38 as core::ffi::c_int],
                [59 as core::ffi::c_int, 46 as core::ffi::c_int],
                [78 as core::ffi::c_int, 53 as core::ffi::c_int],
                [98 as core::ffi::c_int, 60 as core::ffi::c_int],
                [118 as core::ffi::c_int, 65 as core::ffi::c_int],
                [137 as core::ffi::c_int, 70 as core::ffi::c_int],
                [157 as core::ffi::c_int, 75 as core::ffi::c_int],
                [177 as core::ffi::c_int, 80 as core::ffi::c_int],
                [196 as core::ffi::c_int, 84 as core::ffi::c_int],
                [216 as core::ffi::c_int, 88 as core::ffi::c_int],
                [235 as core::ffi::c_int, 92 as core::ffi::c_int],
                [255 as core::ffi::c_int, 96 as core::ffi::c_int],
            ],
            num_y_points: 14 as core::ffi::c_int,
            scaling_points_cb: [
                [0 as core::ffi::c_int, 0 as core::ffi::c_int],
                [255 as core::ffi::c_int, 0 as core::ffi::c_int],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 2 as core::ffi::c_int,
            scaling_points_cr: [
                [0 as core::ffi::c_int, 0 as core::ffi::c_int],
                [255 as core::ffi::c_int, 0 as core::ffi::c_int],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cr_points: 2 as core::ffi::c_int,
            scaling_shift: 11 as core::ffi::c_int,
            ar_coeff_lag: 3 as core::ffi::c_int,
            ar_coeffs_y: [
                4 as core::ffi::c_int,
                1 as core::ffi::c_int,
                3 as core::ffi::c_int,
                0 as core::ffi::c_int,
                1 as core::ffi::c_int,
                -(3 as core::ffi::c_int),
                8 as core::ffi::c_int,
                -(3 as core::ffi::c_int),
                7 as core::ffi::c_int,
                -(23 as core::ffi::c_int),
                1 as core::ffi::c_int,
                -(25 as core::ffi::c_int),
                0 as core::ffi::c_int,
                -(10 as core::ffi::c_int),
                6 as core::ffi::c_int,
                -(17 as core::ffi::c_int),
                -(4 as core::ffi::c_int),
                53 as core::ffi::c_int,
                36 as core::ffi::c_int,
                5 as core::ffi::c_int,
                -(5 as core::ffi::c_int),
                -(17 as core::ffi::c_int),
                8 as core::ffi::c_int,
                66 as core::ffi::c_int,
            ],
            ar_coeffs_cb: [
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
            ],
            ar_coeffs_cr: [
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
            ],
            ar_coeff_shift: 7 as core::ffi::c_int,
            cb_mult: 128 as core::ffi::c_int,
            cb_luma_mult: 192 as core::ffi::c_int,
            cb_offset: 256 as core::ffi::c_int,
            cr_mult: 128 as core::ffi::c_int,
            cr_luma_mult: 192 as core::ffi::c_int,
            cr_offset: 256 as core::ffi::c_int,
            overlap_flag: 1 as core::ffi::c_int,
            clip_to_restricted_range: 1 as core::ffi::c_int,
            bit_depth: 8 as core::ffi::c_uint,
            chroma_scaling_from_luma: 0 as core::ffi::c_int,
            grain_scale_shift: 0 as core::ffi::c_int,
            random_seed: 45231 as uint16_t,
        };
        init
    },
    {
        let mut init = aom_film_grain_t {
            apply_grain: 1 as core::ffi::c_int,
            update_parameters: 1 as core::ffi::c_int,
            scaling_points_y: [
                [0 as core::ffi::c_int, 96 as core::ffi::c_int],
                [255 as core::ffi::c_int, 96 as core::ffi::c_int],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_y_points: 2 as core::ffi::c_int,
            scaling_points_cb: [
                [0 as core::ffi::c_int, 62 as core::ffi::c_int],
                [255 as core::ffi::c_int, 62 as core::ffi::c_int],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 2 as core::ffi::c_int,
            scaling_points_cr: [
                [0 as core::ffi::c_int, 62 as core::ffi::c_int],
                [255 as core::ffi::c_int, 62 as core::ffi::c_int],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cr_points: 2 as core::ffi::c_int,
            scaling_shift: 11 as core::ffi::c_int,
            ar_coeff_lag: 3 as core::ffi::c_int,
            ar_coeffs_y: [
                4 as core::ffi::c_int,
                1 as core::ffi::c_int,
                3 as core::ffi::c_int,
                0 as core::ffi::c_int,
                1 as core::ffi::c_int,
                -(3 as core::ffi::c_int),
                8 as core::ffi::c_int,
                -(3 as core::ffi::c_int),
                7 as core::ffi::c_int,
                -(23 as core::ffi::c_int),
                1 as core::ffi::c_int,
                -(25 as core::ffi::c_int),
                0 as core::ffi::c_int,
                -(10 as core::ffi::c_int),
                6 as core::ffi::c_int,
                -(17 as core::ffi::c_int),
                -(4 as core::ffi::c_int),
                53 as core::ffi::c_int,
                36 as core::ffi::c_int,
                5 as core::ffi::c_int,
                -(5 as core::ffi::c_int),
                -(17 as core::ffi::c_int),
                8 as core::ffi::c_int,
                66 as core::ffi::c_int,
            ],
            ar_coeffs_cb: [
                0 as core::ffi::c_int,
                -(2 as core::ffi::c_int),
                -(2 as core::ffi::c_int),
                8 as core::ffi::c_int,
                5 as core::ffi::c_int,
                -(1 as core::ffi::c_int),
                1 as core::ffi::c_int,
                -(1 as core::ffi::c_int),
                5 as core::ffi::c_int,
                16 as core::ffi::c_int,
                -(33 as core::ffi::c_int),
                -(9 as core::ffi::c_int),
                6 as core::ffi::c_int,
                -(1 as core::ffi::c_int),
                -(3 as core::ffi::c_int),
                10 as core::ffi::c_int,
                -(47 as core::ffi::c_int),
                63 as core::ffi::c_int,
                0 as core::ffi::c_int,
                -(15 as core::ffi::c_int),
                3 as core::ffi::c_int,
                11 as core::ffi::c_int,
                -(42 as core::ffi::c_int),
                75 as core::ffi::c_int,
                -(69 as core::ffi::c_int),
            ],
            ar_coeffs_cr: [
                1 as core::ffi::c_int,
                -(1 as core::ffi::c_int),
                -(1 as core::ffi::c_int),
                9 as core::ffi::c_int,
                5 as core::ffi::c_int,
                0 as core::ffi::c_int,
                1 as core::ffi::c_int,
                -(1 as core::ffi::c_int),
                5 as core::ffi::c_int,
                15 as core::ffi::c_int,
                -(32 as core::ffi::c_int),
                -(10 as core::ffi::c_int),
                8 as core::ffi::c_int,
                -(2 as core::ffi::c_int),
                -(4 as core::ffi::c_int),
                11 as core::ffi::c_int,
                -(46 as core::ffi::c_int),
                62 as core::ffi::c_int,
                1 as core::ffi::c_int,
                -(16 as core::ffi::c_int),
                3 as core::ffi::c_int,
                13 as core::ffi::c_int,
                -(43 as core::ffi::c_int),
                75 as core::ffi::c_int,
                -(55 as core::ffi::c_int),
            ],
            ar_coeff_shift: 7 as core::ffi::c_int,
            cb_mult: 128 as core::ffi::c_int,
            cb_luma_mult: 192 as core::ffi::c_int,
            cb_offset: 256 as core::ffi::c_int,
            cr_mult: 128 as core::ffi::c_int,
            cr_luma_mult: 192 as core::ffi::c_int,
            cr_offset: 256 as core::ffi::c_int,
            overlap_flag: 1 as core::ffi::c_int,
            clip_to_restricted_range: 0 as core::ffi::c_int,
            bit_depth: 8 as core::ffi::c_uint,
            chroma_scaling_from_luma: 0 as core::ffi::c_int,
            grain_scale_shift: 0 as core::ffi::c_int,
            random_seed: 45231 as uint16_t,
        };
        init
    },
    {
        let mut init = aom_film_grain_t {
            apply_grain: 1 as core::ffi::c_int,
            update_parameters: 0 as core::ffi::c_int,
            scaling_points_y: [
                [0 as core::ffi::c_int, 48 as core::ffi::c_int],
                [255 as core::ffi::c_int, 48 as core::ffi::c_int],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_y_points: 2 as core::ffi::c_int,
            scaling_points_cb: [
                [0 as core::ffi::c_int, 32 as core::ffi::c_int],
                [255 as core::ffi::c_int, 32 as core::ffi::c_int],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 2 as core::ffi::c_int,
            scaling_points_cr: [
                [0 as core::ffi::c_int, 32 as core::ffi::c_int],
                [255 as core::ffi::c_int, 32 as core::ffi::c_int],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cr_points: 2 as core::ffi::c_int,
            scaling_shift: 10 as core::ffi::c_int,
            ar_coeff_lag: 2 as core::ffi::c_int,
            ar_coeffs_y: [
                10 as core::ffi::c_int,
                -(30 as core::ffi::c_int),
                -(20 as core::ffi::c_int),
                -(39 as core::ffi::c_int),
                1 as core::ffi::c_int,
                -(24 as core::ffi::c_int),
                12 as core::ffi::c_int,
                103 as core::ffi::c_int,
                60 as core::ffi::c_int,
                -(9 as core::ffi::c_int),
                -(24 as core::ffi::c_int),
                113 as core::ffi::c_int,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
            ],
            ar_coeffs_cb: [
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                127 as core::ffi::c_int,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
            ],
            ar_coeffs_cr: [
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                127 as core::ffi::c_int,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
            ],
            ar_coeff_shift: 8 as core::ffi::c_int,
            cb_mult: 128 as core::ffi::c_int,
            cb_luma_mult: 192 as core::ffi::c_int,
            cb_offset: 256 as core::ffi::c_int,
            cr_mult: 128 as core::ffi::c_int,
            cr_luma_mult: 192 as core::ffi::c_int,
            cr_offset: 256 as core::ffi::c_int,
            overlap_flag: 1 as core::ffi::c_int,
            clip_to_restricted_range: 0 as core::ffi::c_int,
            bit_depth: 8 as core::ffi::c_uint,
            chroma_scaling_from_luma: 0 as core::ffi::c_int,
            grain_scale_shift: 0 as core::ffi::c_int,
            random_seed: 45231 as uint16_t,
        };
        init
    },
    {
        let mut init = aom_film_grain_t {
            apply_grain: 1 as core::ffi::c_int,
            update_parameters: 1 as core::ffi::c_int,
            scaling_points_y: [
                [0 as core::ffi::c_int, 48 as core::ffi::c_int],
                [255 as core::ffi::c_int, 48 as core::ffi::c_int],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_y_points: 2 as core::ffi::c_int,
            scaling_points_cb: [
                [0 as core::ffi::c_int, 32 as core::ffi::c_int],
                [255 as core::ffi::c_int, 32 as core::ffi::c_int],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 2 as core::ffi::c_int,
            scaling_points_cr: [
                [0 as core::ffi::c_int, 32 as core::ffi::c_int],
                [255 as core::ffi::c_int, 32 as core::ffi::c_int],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cr_points: 2 as core::ffi::c_int,
            scaling_shift: 10 as core::ffi::c_int,
            ar_coeff_lag: 2 as core::ffi::c_int,
            ar_coeffs_y: [
                10 as core::ffi::c_int,
                -(30 as core::ffi::c_int),
                -(20 as core::ffi::c_int),
                -(39 as core::ffi::c_int),
                1 as core::ffi::c_int,
                -(24 as core::ffi::c_int),
                12 as core::ffi::c_int,
                103 as core::ffi::c_int,
                60 as core::ffi::c_int,
                -(9 as core::ffi::c_int),
                -(24 as core::ffi::c_int),
                113 as core::ffi::c_int,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
            ],
            ar_coeffs_cb: [
                -(7 as core::ffi::c_int),
                -(6 as core::ffi::c_int),
                -(48 as core::ffi::c_int),
                -(22 as core::ffi::c_int),
                2 as core::ffi::c_int,
                -(3 as core::ffi::c_int),
                -(45 as core::ffi::c_int),
                73 as core::ffi::c_int,
                -(11 as core::ffi::c_int),
                -(26 as core::ffi::c_int),
                -(52 as core::ffi::c_int),
                76 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
            ],
            ar_coeffs_cr: [
                -(7 as core::ffi::c_int),
                -(6 as core::ffi::c_int),
                -(48 as core::ffi::c_int),
                -(22 as core::ffi::c_int),
                2 as core::ffi::c_int,
                -(3 as core::ffi::c_int),
                -(45 as core::ffi::c_int),
                73 as core::ffi::c_int,
                -(11 as core::ffi::c_int),
                -(26 as core::ffi::c_int),
                -(52 as core::ffi::c_int),
                76 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
            ],
            ar_coeff_shift: 8 as core::ffi::c_int,
            cb_mult: 128 as core::ffi::c_int,
            cb_luma_mult: 192 as core::ffi::c_int,
            cb_offset: 256 as core::ffi::c_int,
            cr_mult: 128 as core::ffi::c_int,
            cr_luma_mult: 192 as core::ffi::c_int,
            cr_offset: 256 as core::ffi::c_int,
            overlap_flag: 1 as core::ffi::c_int,
            clip_to_restricted_range: 0 as core::ffi::c_int,
            bit_depth: 8 as core::ffi::c_uint,
            chroma_scaling_from_luma: 0 as core::ffi::c_int,
            grain_scale_shift: 0 as core::ffi::c_int,
            random_seed: 45231 as uint16_t,
        };
        init
    },
    {
        let mut init = aom_film_grain_t {
            apply_grain: 1 as core::ffi::c_int,
            update_parameters: 0 as core::ffi::c_int,
            scaling_points_y: [
                [0 as core::ffi::c_int, 32 as core::ffi::c_int],
                [255 as core::ffi::c_int, 32 as core::ffi::c_int],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_y_points: 2 as core::ffi::c_int,
            scaling_points_cb: [
                [0 as core::ffi::c_int, 48 as core::ffi::c_int],
                [32 as core::ffi::c_int, 45 as core::ffi::c_int],
                [64 as core::ffi::c_int, 42 as core::ffi::c_int],
                [96 as core::ffi::c_int, 38 as core::ffi::c_int],
                [128 as core::ffi::c_int, 34 as core::ffi::c_int],
                [159 as core::ffi::c_int, 29 as core::ffi::c_int],
                [191 as core::ffi::c_int, 24 as core::ffi::c_int],
                [223 as core::ffi::c_int, 17 as core::ffi::c_int],
                [255 as core::ffi::c_int, 0 as core::ffi::c_int],
                [0; 2],
            ],
            num_cb_points: 9 as core::ffi::c_int,
            scaling_points_cr: [
                [0 as core::ffi::c_int, 0 as core::ffi::c_int],
                [32 as core::ffi::c_int, 17 as core::ffi::c_int],
                [64 as core::ffi::c_int, 24 as core::ffi::c_int],
                [96 as core::ffi::c_int, 29 as core::ffi::c_int],
                [128 as core::ffi::c_int, 34 as core::ffi::c_int],
                [159 as core::ffi::c_int, 38 as core::ffi::c_int],
                [191 as core::ffi::c_int, 42 as core::ffi::c_int],
                [223 as core::ffi::c_int, 45 as core::ffi::c_int],
                [255 as core::ffi::c_int, 48 as core::ffi::c_int],
                [0; 2],
            ],
            num_cr_points: 9 as core::ffi::c_int,
            scaling_shift: 10 as core::ffi::c_int,
            ar_coeff_lag: 3 as core::ffi::c_int,
            ar_coeffs_y: [
                7 as core::ffi::c_int,
                -(9 as core::ffi::c_int),
                2 as core::ffi::c_int,
                4 as core::ffi::c_int,
                7 as core::ffi::c_int,
                -(12 as core::ffi::c_int),
                7 as core::ffi::c_int,
                -(18 as core::ffi::c_int),
                18 as core::ffi::c_int,
                -(30 as core::ffi::c_int),
                -(27 as core::ffi::c_int),
                -(42 as core::ffi::c_int),
                13 as core::ffi::c_int,
                -(20 as core::ffi::c_int),
                7 as core::ffi::c_int,
                -(18 as core::ffi::c_int),
                6 as core::ffi::c_int,
                107 as core::ffi::c_int,
                55 as core::ffi::c_int,
                -(2 as core::ffi::c_int),
                -(4 as core::ffi::c_int),
                -(9 as core::ffi::c_int),
                -(22 as core::ffi::c_int),
                113 as core::ffi::c_int,
            ],
            ar_coeffs_cb: [
                -(3 as core::ffi::c_int),
                -(1 as core::ffi::c_int),
                -(4 as core::ffi::c_int),
                3 as core::ffi::c_int,
                -(6 as core::ffi::c_int),
                -(2 as core::ffi::c_int),
                3 as core::ffi::c_int,
                1 as core::ffi::c_int,
                -(4 as core::ffi::c_int),
                -(10 as core::ffi::c_int),
                -(10 as core::ffi::c_int),
                -(5 as core::ffi::c_int),
                -(5 as core::ffi::c_int),
                -(3 as core::ffi::c_int),
                -(1 as core::ffi::c_int),
                -(13 as core::ffi::c_int),
                -(28 as core::ffi::c_int),
                -(25 as core::ffi::c_int),
                -(31 as core::ffi::c_int),
                -(6 as core::ffi::c_int),
                -(4 as core::ffi::c_int),
                14 as core::ffi::c_int,
                -(64 as core::ffi::c_int),
                66 as core::ffi::c_int,
                0 as core::ffi::c_int,
            ],
            ar_coeffs_cr: [
                0 as core::ffi::c_int,
                4 as core::ffi::c_int,
                -(3 as core::ffi::c_int),
                13 as core::ffi::c_int,
                0 as core::ffi::c_int,
                1 as core::ffi::c_int,
                -(3 as core::ffi::c_int),
                0 as core::ffi::c_int,
                -(3 as core::ffi::c_int),
                -(10 as core::ffi::c_int),
                -(68 as core::ffi::c_int),
                -(4 as core::ffi::c_int),
                -(2 as core::ffi::c_int),
                -(5 as core::ffi::c_int),
                2 as core::ffi::c_int,
                -(3 as core::ffi::c_int),
                -(20 as core::ffi::c_int),
                62 as core::ffi::c_int,
                -(31 as core::ffi::c_int),
                0 as core::ffi::c_int,
                -(4 as core::ffi::c_int),
                -(1 as core::ffi::c_int),
                -(8 as core::ffi::c_int),
                -(29 as core::ffi::c_int),
                0 as core::ffi::c_int,
            ],
            ar_coeff_shift: 8 as core::ffi::c_int,
            cb_mult: 128 as core::ffi::c_int,
            cb_luma_mult: 192 as core::ffi::c_int,
            cb_offset: 256 as core::ffi::c_int,
            cr_mult: 128 as core::ffi::c_int,
            cr_luma_mult: 192 as core::ffi::c_int,
            cr_offset: 256 as core::ffi::c_int,
            overlap_flag: 1 as core::ffi::c_int,
            clip_to_restricted_range: 1 as core::ffi::c_int,
            bit_depth: 8 as core::ffi::c_uint,
            chroma_scaling_from_luma: 0 as core::ffi::c_int,
            grain_scale_shift: 0 as core::ffi::c_int,
            random_seed: 1357 as uint16_t,
        };
        init
    },
    {
        let mut init = aom_film_grain_t {
            apply_grain: 1 as core::ffi::c_int,
            update_parameters: 1 as core::ffi::c_int,
            scaling_points_y: [
                [16 as core::ffi::c_int, 0 as core::ffi::c_int],
                [24 as core::ffi::c_int, 49 as core::ffi::c_int],
                [39 as core::ffi::c_int, 69 as core::ffi::c_int],
                [46 as core::ffi::c_int, 84 as core::ffi::c_int],
                [53 as core::ffi::c_int, 91 as core::ffi::c_int],
                [63 as core::ffi::c_int, 100 as core::ffi::c_int],
                [78 as core::ffi::c_int, 114 as core::ffi::c_int],
                [92 as core::ffi::c_int, 134 as core::ffi::c_int],
                [164 as core::ffi::c_int, 139 as core::ffi::c_int],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_y_points: 9 as core::ffi::c_int,
            scaling_points_cb: [
                [16 as core::ffi::c_int, 0 as core::ffi::c_int],
                [20 as core::ffi::c_int, 31 as core::ffi::c_int],
                [26 as core::ffi::c_int, 42 as core::ffi::c_int],
                [33 as core::ffi::c_int, 54 as core::ffi::c_int],
                [40 as core::ffi::c_int, 65 as core::ffi::c_int],
                [47 as core::ffi::c_int, 72 as core::ffi::c_int],
                [56 as core::ffi::c_int, 85 as core::ffi::c_int],
                [84 as core::ffi::c_int, 123 as core::ffi::c_int],
                [152 as core::ffi::c_int, 157 as core::ffi::c_int],
                [0; 2],
            ],
            num_cb_points: 9 as core::ffi::c_int,
            scaling_points_cr: [
                [16 as core::ffi::c_int, 0 as core::ffi::c_int],
                [25 as core::ffi::c_int, 14 as core::ffi::c_int],
                [39 as core::ffi::c_int, 33 as core::ffi::c_int],
                [47 as core::ffi::c_int, 40 as core::ffi::c_int],
                [54 as core::ffi::c_int, 47 as core::ffi::c_int],
                [64 as core::ffi::c_int, 62 as core::ffi::c_int],
                [79 as core::ffi::c_int, 76 as core::ffi::c_int],
                [94 as core::ffi::c_int, 83 as core::ffi::c_int],
                [167 as core::ffi::c_int, 101 as core::ffi::c_int],
                [0; 2],
            ],
            num_cr_points: 9 as core::ffi::c_int,
            scaling_shift: 10 as core::ffi::c_int,
            ar_coeff_lag: 2 as core::ffi::c_int,
            ar_coeffs_y: [
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                -(58 as core::ffi::c_int),
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                -(76 as core::ffi::c_int),
                100 as core::ffi::c_int,
                -(43 as core::ffi::c_int),
                0 as core::ffi::c_int,
                -(51 as core::ffi::c_int),
                82 as core::ffi::c_int,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
            ],
            ar_coeffs_cb: [
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                -(49 as core::ffi::c_int),
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                -(36 as core::ffi::c_int),
                22 as core::ffi::c_int,
                -(30 as core::ffi::c_int),
                0 as core::ffi::c_int,
                -(38 as core::ffi::c_int),
                7 as core::ffi::c_int,
                39 as core::ffi::c_int,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
            ],
            ar_coeffs_cr: [
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                -(47 as core::ffi::c_int),
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                -(31 as core::ffi::c_int),
                31 as core::ffi::c_int,
                -(25 as core::ffi::c_int),
                0 as core::ffi::c_int,
                -(32 as core::ffi::c_int),
                13 as core::ffi::c_int,
                -(100 as core::ffi::c_int),
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
            ],
            ar_coeff_shift: 8 as core::ffi::c_int,
            cb_mult: 128 as core::ffi::c_int,
            cb_luma_mult: 192 as core::ffi::c_int,
            cb_offset: 256 as core::ffi::c_int,
            cr_mult: 128 as core::ffi::c_int,
            cr_luma_mult: 192 as core::ffi::c_int,
            cr_offset: 256 as core::ffi::c_int,
            overlap_flag: 0 as core::ffi::c_int,
            clip_to_restricted_range: 0 as core::ffi::c_int,
            bit_depth: 8 as core::ffi::c_uint,
            chroma_scaling_from_luma: 0 as core::ffi::c_int,
            grain_scale_shift: 0 as core::ffi::c_int,
            random_seed: 45231 as uint16_t,
        };
        init
    },
    {
        let mut init = aom_film_grain_t {
            apply_grain: 1 as core::ffi::c_int,
            update_parameters: 1 as core::ffi::c_int,
            scaling_points_y: [
                [0 as core::ffi::c_int, 48 as core::ffi::c_int],
                [20 as core::ffi::c_int, 46 as core::ffi::c_int],
                [39 as core::ffi::c_int, 44 as core::ffi::c_int],
                [59 as core::ffi::c_int, 42 as core::ffi::c_int],
                [78 as core::ffi::c_int, 40 as core::ffi::c_int],
                [98 as core::ffi::c_int, 38 as core::ffi::c_int],
                [118 as core::ffi::c_int, 35 as core::ffi::c_int],
                [137 as core::ffi::c_int, 33 as core::ffi::c_int],
                [157 as core::ffi::c_int, 30 as core::ffi::c_int],
                [177 as core::ffi::c_int, 27 as core::ffi::c_int],
                [196 as core::ffi::c_int, 23 as core::ffi::c_int],
                [216 as core::ffi::c_int, 19 as core::ffi::c_int],
                [235 as core::ffi::c_int, 13 as core::ffi::c_int],
                [255 as core::ffi::c_int, 0 as core::ffi::c_int],
            ],
            num_y_points: 14 as core::ffi::c_int,
            scaling_points_cb: [
                [0 as core::ffi::c_int, 0 as core::ffi::c_int],
                [255 as core::ffi::c_int, 0 as core::ffi::c_int],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 0 as core::ffi::c_int,
            scaling_points_cr: [
                [0 as core::ffi::c_int, 0 as core::ffi::c_int],
                [255 as core::ffi::c_int, 0 as core::ffi::c_int],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cr_points: 0 as core::ffi::c_int,
            scaling_shift: 10 as core::ffi::c_int,
            ar_coeff_lag: 2 as core::ffi::c_int,
            ar_coeffs_y: [
                10 as core::ffi::c_int,
                -(30 as core::ffi::c_int),
                -(20 as core::ffi::c_int),
                -(39 as core::ffi::c_int),
                1 as core::ffi::c_int,
                -(24 as core::ffi::c_int),
                12 as core::ffi::c_int,
                103 as core::ffi::c_int,
                60 as core::ffi::c_int,
                -(9 as core::ffi::c_int),
                -(24 as core::ffi::c_int),
                113 as core::ffi::c_int,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
            ],
            ar_coeffs_cb: [
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
            ],
            ar_coeffs_cr: [
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
            ],
            ar_coeff_shift: 8 as core::ffi::c_int,
            cb_mult: 128 as core::ffi::c_int,
            cb_luma_mult: 192 as core::ffi::c_int,
            cb_offset: 256 as core::ffi::c_int,
            cr_mult: 128 as core::ffi::c_int,
            cr_luma_mult: 192 as core::ffi::c_int,
            cr_offset: 256 as core::ffi::c_int,
            overlap_flag: 1 as core::ffi::c_int,
            clip_to_restricted_range: 0 as core::ffi::c_int,
            bit_depth: 8 as core::ffi::c_uint,
            chroma_scaling_from_luma: 0 as core::ffi::c_int,
            grain_scale_shift: 0 as core::ffi::c_int,
            random_seed: 45231 as uint16_t,
        };
        init
    },
    {
        let mut init = aom_film_grain_t {
            apply_grain: 1 as core::ffi::c_int,
            update_parameters: 1 as core::ffi::c_int,
            scaling_points_y: [
                [0 as core::ffi::c_int, 0 as core::ffi::c_int],
                [20 as core::ffi::c_int, 13 as core::ffi::c_int],
                [39 as core::ffi::c_int, 19 as core::ffi::c_int],
                [59 as core::ffi::c_int, 23 as core::ffi::c_int],
                [78 as core::ffi::c_int, 27 as core::ffi::c_int],
                [98 as core::ffi::c_int, 30 as core::ffi::c_int],
                [118 as core::ffi::c_int, 33 as core::ffi::c_int],
                [137 as core::ffi::c_int, 35 as core::ffi::c_int],
                [157 as core::ffi::c_int, 38 as core::ffi::c_int],
                [177 as core::ffi::c_int, 40 as core::ffi::c_int],
                [196 as core::ffi::c_int, 42 as core::ffi::c_int],
                [216 as core::ffi::c_int, 44 as core::ffi::c_int],
                [235 as core::ffi::c_int, 46 as core::ffi::c_int],
                [255 as core::ffi::c_int, 48 as core::ffi::c_int],
            ],
            num_y_points: 14 as core::ffi::c_int,
            scaling_points_cb: [
                [0 as core::ffi::c_int, 0 as core::ffi::c_int],
                [255 as core::ffi::c_int, 0 as core::ffi::c_int],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 0 as core::ffi::c_int,
            scaling_points_cr: [
                [0 as core::ffi::c_int, 0 as core::ffi::c_int],
                [255 as core::ffi::c_int, 0 as core::ffi::c_int],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cr_points: 0 as core::ffi::c_int,
            scaling_shift: 10 as core::ffi::c_int,
            ar_coeff_lag: 2 as core::ffi::c_int,
            ar_coeffs_y: [
                10 as core::ffi::c_int,
                -(30 as core::ffi::c_int),
                -(20 as core::ffi::c_int),
                -(39 as core::ffi::c_int),
                1 as core::ffi::c_int,
                -(24 as core::ffi::c_int),
                12 as core::ffi::c_int,
                103 as core::ffi::c_int,
                60 as core::ffi::c_int,
                -(9 as core::ffi::c_int),
                -(24 as core::ffi::c_int),
                113 as core::ffi::c_int,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
            ],
            ar_coeffs_cb: [
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
            ],
            ar_coeffs_cr: [
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0 as core::ffi::c_int,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
            ],
            ar_coeff_shift: 8 as core::ffi::c_int,
            cb_mult: 128 as core::ffi::c_int,
            cb_luma_mult: 192 as core::ffi::c_int,
            cb_offset: 256 as core::ffi::c_int,
            cr_mult: 128 as core::ffi::c_int,
            cr_luma_mult: 192 as core::ffi::c_int,
            cr_offset: 256 as core::ffi::c_int,
            overlap_flag: 1 as core::ffi::c_int,
            clip_to_restricted_range: 1 as core::ffi::c_int,
            bit_depth: 8 as core::ffi::c_uint,
            chroma_scaling_from_luma: 0 as core::ffi::c_int,
            grain_scale_shift: 0 as core::ffi::c_int,
            random_seed: 45231 as uint16_t,
        };
        init
    },
    {
        let mut init = aom_film_grain_t {
            apply_grain: 1 as core::ffi::c_int,
            update_parameters: 1 as core::ffi::c_int,
            scaling_points_y: [
                [0 as core::ffi::c_int, 96 as core::ffi::c_int],
                [255 as core::ffi::c_int, 96 as core::ffi::c_int],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_y_points: 1 as core::ffi::c_int,
            scaling_points_cb: [
                [0 as core::ffi::c_int, 96 as core::ffi::c_int],
                [255 as core::ffi::c_int, 96 as core::ffi::c_int],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 0 as core::ffi::c_int,
            scaling_points_cr: [
                [0 as core::ffi::c_int, 96 as core::ffi::c_int],
                [255 as core::ffi::c_int, 96 as core::ffi::c_int],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cr_points: 0 as core::ffi::c_int,
            scaling_shift: 11 as core::ffi::c_int,
            ar_coeff_lag: 2 as core::ffi::c_int,
            ar_coeffs_y: [
                5 as core::ffi::c_int,
                -(15 as core::ffi::c_int),
                -(10 as core::ffi::c_int),
                -(19 as core::ffi::c_int),
                0 as core::ffi::c_int,
                -(12 as core::ffi::c_int),
                6 as core::ffi::c_int,
                51 as core::ffi::c_int,
                30 as core::ffi::c_int,
                -(5 as core::ffi::c_int),
                -(12 as core::ffi::c_int),
                56 as core::ffi::c_int,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
            ],
            ar_coeffs_cb: [
                2 as core::ffi::c_int,
                2 as core::ffi::c_int,
                -(24 as core::ffi::c_int),
                -(5 as core::ffi::c_int),
                1 as core::ffi::c_int,
                1 as core::ffi::c_int,
                -(18 as core::ffi::c_int),
                37 as core::ffi::c_int,
                -(2 as core::ffi::c_int),
                0 as core::ffi::c_int,
                -(15 as core::ffi::c_int),
                39 as core::ffi::c_int,
                -(70 as core::ffi::c_int),
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
            ],
            ar_coeffs_cr: [
                2 as core::ffi::c_int,
                3 as core::ffi::c_int,
                -(24 as core::ffi::c_int),
                -(5 as core::ffi::c_int),
                -(1 as core::ffi::c_int),
                0 as core::ffi::c_int,
                -(18 as core::ffi::c_int),
                38 as core::ffi::c_int,
                -(2 as core::ffi::c_int),
                0 as core::ffi::c_int,
                -(15 as core::ffi::c_int),
                39 as core::ffi::c_int,
                -(55 as core::ffi::c_int),
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
            ],
            ar_coeff_shift: 7 as core::ffi::c_int,
            cb_mult: 128 as core::ffi::c_int,
            cb_luma_mult: 192 as core::ffi::c_int,
            cb_offset: 256 as core::ffi::c_int,
            cr_mult: 128 as core::ffi::c_int,
            cr_luma_mult: 192 as core::ffi::c_int,
            cr_offset: 256 as core::ffi::c_int,
            overlap_flag: 1 as core::ffi::c_int,
            clip_to_restricted_range: 0 as core::ffi::c_int,
            bit_depth: 8 as core::ffi::c_uint,
            chroma_scaling_from_luma: 1 as core::ffi::c_int,
            grain_scale_shift: 0 as core::ffi::c_int,
            random_seed: 45231 as uint16_t,
        };
        init
    },
    {
        let mut init = aom_film_grain_t {
            apply_grain: 1 as core::ffi::c_int,
            update_parameters: 1 as core::ffi::c_int,
            scaling_points_y: [
                [16 as core::ffi::c_int, 0 as core::ffi::c_int],
                [58 as core::ffi::c_int, 126 as core::ffi::c_int],
                [87 as core::ffi::c_int, 120 as core::ffi::c_int],
                [97 as core::ffi::c_int, 122 as core::ffi::c_int],
                [112 as core::ffi::c_int, 125 as core::ffi::c_int],
                [126 as core::ffi::c_int, 131 as core::ffi::c_int],
                [141 as core::ffi::c_int, 139 as core::ffi::c_int],
                [199 as core::ffi::c_int, 153 as core::ffi::c_int],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_y_points: 8 as core::ffi::c_int,
            scaling_points_cb: [
                [16 as core::ffi::c_int, 0 as core::ffi::c_int],
                [59 as core::ffi::c_int, 68 as core::ffi::c_int],
                [66 as core::ffi::c_int, 76 as core::ffi::c_int],
                [73 as core::ffi::c_int, 82 as core::ffi::c_int],
                [79 as core::ffi::c_int, 85 as core::ffi::c_int],
                [86 as core::ffi::c_int, 86 as core::ffi::c_int],
                [151 as core::ffi::c_int, 95 as core::ffi::c_int],
                [192 as core::ffi::c_int, 101 as core::ffi::c_int],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 8 as core::ffi::c_int,
            scaling_points_cr: [
                [16 as core::ffi::c_int, 0 as core::ffi::c_int],
                [59 as core::ffi::c_int, 64 as core::ffi::c_int],
                [89 as core::ffi::c_int, 80 as core::ffi::c_int],
                [99 as core::ffi::c_int, 86 as core::ffi::c_int],
                [114 as core::ffi::c_int, 90 as core::ffi::c_int],
                [129 as core::ffi::c_int, 93 as core::ffi::c_int],
                [144 as core::ffi::c_int, 97 as core::ffi::c_int],
                [203 as core::ffi::c_int, 85 as core::ffi::c_int],
                [0; 2],
                [0; 2],
            ],
            num_cr_points: 8 as core::ffi::c_int,
            scaling_shift: 10 as core::ffi::c_int,
            ar_coeff_lag: 3 as core::ffi::c_int,
            ar_coeffs_y: [
                4 as core::ffi::c_int,
                1 as core::ffi::c_int,
                3 as core::ffi::c_int,
                0 as core::ffi::c_int,
                1 as core::ffi::c_int,
                -(3 as core::ffi::c_int),
                8 as core::ffi::c_int,
                -(3 as core::ffi::c_int),
                7 as core::ffi::c_int,
                -(23 as core::ffi::c_int),
                1 as core::ffi::c_int,
                -(25 as core::ffi::c_int),
                0 as core::ffi::c_int,
                -(10 as core::ffi::c_int),
                6 as core::ffi::c_int,
                -(17 as core::ffi::c_int),
                -(4 as core::ffi::c_int),
                53 as core::ffi::c_int,
                36 as core::ffi::c_int,
                5 as core::ffi::c_int,
                -(5 as core::ffi::c_int),
                -(17 as core::ffi::c_int),
                8 as core::ffi::c_int,
                66 as core::ffi::c_int,
            ],
            ar_coeffs_cb: [
                0 as core::ffi::c_int,
                -(2 as core::ffi::c_int),
                -(2 as core::ffi::c_int),
                8 as core::ffi::c_int,
                5 as core::ffi::c_int,
                -(1 as core::ffi::c_int),
                1 as core::ffi::c_int,
                -(1 as core::ffi::c_int),
                5 as core::ffi::c_int,
                16 as core::ffi::c_int,
                -(33 as core::ffi::c_int),
                -(9 as core::ffi::c_int),
                6 as core::ffi::c_int,
                -(1 as core::ffi::c_int),
                -(3 as core::ffi::c_int),
                10 as core::ffi::c_int,
                -(47 as core::ffi::c_int),
                63 as core::ffi::c_int,
                0 as core::ffi::c_int,
                -(15 as core::ffi::c_int),
                3 as core::ffi::c_int,
                11 as core::ffi::c_int,
                -(42 as core::ffi::c_int),
                75 as core::ffi::c_int,
                -(69 as core::ffi::c_int),
            ],
            ar_coeffs_cr: [
                1 as core::ffi::c_int,
                -(1 as core::ffi::c_int),
                -(1 as core::ffi::c_int),
                9 as core::ffi::c_int,
                5 as core::ffi::c_int,
                0 as core::ffi::c_int,
                1 as core::ffi::c_int,
                -(1 as core::ffi::c_int),
                5 as core::ffi::c_int,
                15 as core::ffi::c_int,
                -(32 as core::ffi::c_int),
                -(10 as core::ffi::c_int),
                8 as core::ffi::c_int,
                -(2 as core::ffi::c_int),
                -(4 as core::ffi::c_int),
                11 as core::ffi::c_int,
                -(46 as core::ffi::c_int),
                62 as core::ffi::c_int,
                1 as core::ffi::c_int,
                -(16 as core::ffi::c_int),
                3 as core::ffi::c_int,
                13 as core::ffi::c_int,
                -(43 as core::ffi::c_int),
                75 as core::ffi::c_int,
                -(55 as core::ffi::c_int),
            ],
            ar_coeff_shift: 7 as core::ffi::c_int,
            cb_mult: 128 as core::ffi::c_int,
            cb_luma_mult: 192 as core::ffi::c_int,
            cb_offset: 256 as core::ffi::c_int,
            cr_mult: 128 as core::ffi::c_int,
            cr_luma_mult: 192 as core::ffi::c_int,
            cr_offset: 256 as core::ffi::c_int,
            overlap_flag: 1 as core::ffi::c_int,
            clip_to_restricted_range: 0 as core::ffi::c_int,
            bit_depth: 8 as core::ffi::c_uint,
            chroma_scaling_from_luma: 0 as core::ffi::c_int,
            grain_scale_shift: 2 as core::ffi::c_int,
            random_seed: 45231 as uint16_t,
        };
        init
    },
];
#[inline]
unsafe extern "C-unwind" fn av1_get_gfu_boost_projection_factor(
    mut min_factor: core::ffi::c_double,
    mut max_factor: core::ffi::c_double,
    mut frame_count: core::ffi::c_int,
) -> core::ffi::c_double {
    let mut factor: core::ffi::c_double = sqrt(frame_count as core::ffi::c_double);
    factor = if factor < max_factor { factor } else { max_factor };
    factor = if factor > min_factor { factor } else { min_factor };
    factor = 200.0f64 + 10.0f64 * factor;
    return factor;
}
#[inline]
unsafe extern "C-unwind" fn get_gfu_boost_from_r0_lap(
    mut min_factor: core::ffi::c_double,
    mut max_factor: core::ffi::c_double,
    mut r0: core::ffi::c_double,
    mut frames_to_key: core::ffi::c_int,
) -> core::ffi::c_int {
    let mut factor: core::ffi::c_double = av1_get_gfu_boost_projection_factor(
        min_factor,
        max_factor,
        frames_to_key,
    );
    let boost: core::ffi::c_int = rint(factor / r0) as core::ffi::c_int;
    return boost;
}
pub const MIN_BOOST_COMBINE_FACTOR: core::ffi::c_double = 4.0f64;
pub const MAX_BOOST_COMBINE_FACTOR: core::ffi::c_double = 12.0f64;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_default_tx_type_probs")]
pub static mut default_tx_type_probs: [[[core::ffi::c_int; 16]; 19]; 7] = [
    [
        [
            221 as core::ffi::c_int,
            189 as core::ffi::c_int,
            214 as core::ffi::c_int,
            292 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            2 as core::ffi::c_int,
            38 as core::ffi::c_int,
            68 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            262 as core::ffi::c_int,
            203 as core::ffi::c_int,
            216 as core::ffi::c_int,
            239 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            1 as core::ffi::c_int,
            37 as core::ffi::c_int,
            66 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            315 as core::ffi::c_int,
            231 as core::ffi::c_int,
            239 as core::ffi::c_int,
            226 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            13 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1024 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1024 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            222 as core::ffi::c_int,
            188 as core::ffi::c_int,
            214 as core::ffi::c_int,
            287 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            2 as core::ffi::c_int,
            50 as core::ffi::c_int,
            61 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            256 as core::ffi::c_int,
            182 as core::ffi::c_int,
            205 as core::ffi::c_int,
            282 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            2 as core::ffi::c_int,
            21 as core::ffi::c_int,
            76 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            281 as core::ffi::c_int,
            214 as core::ffi::c_int,
            217 as core::ffi::c_int,
            222 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            1 as core::ffi::c_int,
            48 as core::ffi::c_int,
            41 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            263 as core::ffi::c_int,
            194 as core::ffi::c_int,
            225 as core::ffi::c_int,
            225 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            2 as core::ffi::c_int,
            15 as core::ffi::c_int,
            100 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1024 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1024 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1024 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1024 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            170 as core::ffi::c_int,
            192 as core::ffi::c_int,
            242 as core::ffi::c_int,
            293 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            1 as core::ffi::c_int,
            68 as core::ffi::c_int,
            58 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            199 as core::ffi::c_int,
            210 as core::ffi::c_int,
            213 as core::ffi::c_int,
            291 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            1 as core::ffi::c_int,
            14 as core::ffi::c_int,
            96 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1024 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1024 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1024 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1024 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
    ],
    [
        [
            106 as core::ffi::c_int,
            69 as core::ffi::c_int,
            107 as core::ffi::c_int,
            278 as core::ffi::c_int,
            9 as core::ffi::c_int,
            15 as core::ffi::c_int,
            20 as core::ffi::c_int,
            45 as core::ffi::c_int,
            49 as core::ffi::c_int,
            23 as core::ffi::c_int,
            23 as core::ffi::c_int,
            88 as core::ffi::c_int,
            36 as core::ffi::c_int,
            74 as core::ffi::c_int,
            25 as core::ffi::c_int,
            57 as core::ffi::c_int,
        ],
        [
            105 as core::ffi::c_int,
            72 as core::ffi::c_int,
            81 as core::ffi::c_int,
            98 as core::ffi::c_int,
            45 as core::ffi::c_int,
            49 as core::ffi::c_int,
            47 as core::ffi::c_int,
            50 as core::ffi::c_int,
            56 as core::ffi::c_int,
            72 as core::ffi::c_int,
            30 as core::ffi::c_int,
            81 as core::ffi::c_int,
            33 as core::ffi::c_int,
            95 as core::ffi::c_int,
            27 as core::ffi::c_int,
            83 as core::ffi::c_int,
        ],
        [
            211 as core::ffi::c_int,
            105 as core::ffi::c_int,
            109 as core::ffi::c_int,
            120 as core::ffi::c_int,
            57 as core::ffi::c_int,
            62 as core::ffi::c_int,
            43 as core::ffi::c_int,
            49 as core::ffi::c_int,
            52 as core::ffi::c_int,
            58 as core::ffi::c_int,
            42 as core::ffi::c_int,
            116 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1008 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            16 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1024 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            131 as core::ffi::c_int,
            57 as core::ffi::c_int,
            98 as core::ffi::c_int,
            172 as core::ffi::c_int,
            19 as core::ffi::c_int,
            40 as core::ffi::c_int,
            37 as core::ffi::c_int,
            64 as core::ffi::c_int,
            69 as core::ffi::c_int,
            22 as core::ffi::c_int,
            41 as core::ffi::c_int,
            52 as core::ffi::c_int,
            51 as core::ffi::c_int,
            77 as core::ffi::c_int,
            35 as core::ffi::c_int,
            59 as core::ffi::c_int,
        ],
        [
            176 as core::ffi::c_int,
            83 as core::ffi::c_int,
            93 as core::ffi::c_int,
            202 as core::ffi::c_int,
            22 as core::ffi::c_int,
            24 as core::ffi::c_int,
            28 as core::ffi::c_int,
            47 as core::ffi::c_int,
            50 as core::ffi::c_int,
            16 as core::ffi::c_int,
            12 as core::ffi::c_int,
            93 as core::ffi::c_int,
            26 as core::ffi::c_int,
            76 as core::ffi::c_int,
            17 as core::ffi::c_int,
            59 as core::ffi::c_int,
        ],
        [
            136 as core::ffi::c_int,
            72 as core::ffi::c_int,
            89 as core::ffi::c_int,
            95 as core::ffi::c_int,
            46 as core::ffi::c_int,
            59 as core::ffi::c_int,
            47 as core::ffi::c_int,
            56 as core::ffi::c_int,
            61 as core::ffi::c_int,
            68 as core::ffi::c_int,
            35 as core::ffi::c_int,
            51 as core::ffi::c_int,
            32 as core::ffi::c_int,
            82 as core::ffi::c_int,
            26 as core::ffi::c_int,
            69 as core::ffi::c_int,
        ],
        [
            122 as core::ffi::c_int,
            80 as core::ffi::c_int,
            87 as core::ffi::c_int,
            105 as core::ffi::c_int,
            49 as core::ffi::c_int,
            47 as core::ffi::c_int,
            46 as core::ffi::c_int,
            46 as core::ffi::c_int,
            57 as core::ffi::c_int,
            52 as core::ffi::c_int,
            13 as core::ffi::c_int,
            90 as core::ffi::c_int,
            19 as core::ffi::c_int,
            103 as core::ffi::c_int,
            15 as core::ffi::c_int,
            93 as core::ffi::c_int,
        ],
        [
            1009 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            15 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1011 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            13 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1024 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1024 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            202 as core::ffi::c_int,
            20 as core::ffi::c_int,
            84 as core::ffi::c_int,
            114 as core::ffi::c_int,
            14 as core::ffi::c_int,
            60 as core::ffi::c_int,
            41 as core::ffi::c_int,
            79 as core::ffi::c_int,
            99 as core::ffi::c_int,
            21 as core::ffi::c_int,
            41 as core::ffi::c_int,
            15 as core::ffi::c_int,
            50 as core::ffi::c_int,
            84 as core::ffi::c_int,
            34 as core::ffi::c_int,
            66 as core::ffi::c_int,
        ],
        [
            196 as core::ffi::c_int,
            44 as core::ffi::c_int,
            23 as core::ffi::c_int,
            72 as core::ffi::c_int,
            30 as core::ffi::c_int,
            22 as core::ffi::c_int,
            28 as core::ffi::c_int,
            57 as core::ffi::c_int,
            67 as core::ffi::c_int,
            13 as core::ffi::c_int,
            4 as core::ffi::c_int,
            165 as core::ffi::c_int,
            15 as core::ffi::c_int,
            148 as core::ffi::c_int,
            9 as core::ffi::c_int,
            131 as core::ffi::c_int,
        ],
        [
            882 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            142 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            840 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            184 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1024 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1024 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
    ],
    [
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
    ],
    [
        [
            213 as core::ffi::c_int,
            110 as core::ffi::c_int,
            141 as core::ffi::c_int,
            269 as core::ffi::c_int,
            12 as core::ffi::c_int,
            16 as core::ffi::c_int,
            15 as core::ffi::c_int,
            19 as core::ffi::c_int,
            21 as core::ffi::c_int,
            11 as core::ffi::c_int,
            38 as core::ffi::c_int,
            68 as core::ffi::c_int,
            22 as core::ffi::c_int,
            29 as core::ffi::c_int,
            16 as core::ffi::c_int,
            24 as core::ffi::c_int,
        ],
        [
            216 as core::ffi::c_int,
            119 as core::ffi::c_int,
            128 as core::ffi::c_int,
            143 as core::ffi::c_int,
            38 as core::ffi::c_int,
            41 as core::ffi::c_int,
            26 as core::ffi::c_int,
            30 as core::ffi::c_int,
            31 as core::ffi::c_int,
            30 as core::ffi::c_int,
            42 as core::ffi::c_int,
            70 as core::ffi::c_int,
            23 as core::ffi::c_int,
            36 as core::ffi::c_int,
            19 as core::ffi::c_int,
            32 as core::ffi::c_int,
        ],
        [
            367 as core::ffi::c_int,
            149 as core::ffi::c_int,
            154 as core::ffi::c_int,
            154 as core::ffi::c_int,
            38 as core::ffi::c_int,
            35 as core::ffi::c_int,
            17 as core::ffi::c_int,
            21 as core::ffi::c_int,
            21 as core::ffi::c_int,
            10 as core::ffi::c_int,
            22 as core::ffi::c_int,
            36 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1022 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            2 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1024 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            219 as core::ffi::c_int,
            96 as core::ffi::c_int,
            127 as core::ffi::c_int,
            191 as core::ffi::c_int,
            21 as core::ffi::c_int,
            40 as core::ffi::c_int,
            25 as core::ffi::c_int,
            32 as core::ffi::c_int,
            34 as core::ffi::c_int,
            18 as core::ffi::c_int,
            45 as core::ffi::c_int,
            45 as core::ffi::c_int,
            33 as core::ffi::c_int,
            39 as core::ffi::c_int,
            26 as core::ffi::c_int,
            33 as core::ffi::c_int,
        ],
        [
            296 as core::ffi::c_int,
            99 as core::ffi::c_int,
            122 as core::ffi::c_int,
            198 as core::ffi::c_int,
            23 as core::ffi::c_int,
            21 as core::ffi::c_int,
            19 as core::ffi::c_int,
            24 as core::ffi::c_int,
            25 as core::ffi::c_int,
            13 as core::ffi::c_int,
            20 as core::ffi::c_int,
            64 as core::ffi::c_int,
            23 as core::ffi::c_int,
            32 as core::ffi::c_int,
            18 as core::ffi::c_int,
            27 as core::ffi::c_int,
        ],
        [
            275 as core::ffi::c_int,
            128 as core::ffi::c_int,
            142 as core::ffi::c_int,
            143 as core::ffi::c_int,
            35 as core::ffi::c_int,
            48 as core::ffi::c_int,
            23 as core::ffi::c_int,
            30 as core::ffi::c_int,
            29 as core::ffi::c_int,
            18 as core::ffi::c_int,
            42 as core::ffi::c_int,
            36 as core::ffi::c_int,
            18 as core::ffi::c_int,
            23 as core::ffi::c_int,
            14 as core::ffi::c_int,
            20 as core::ffi::c_int,
        ],
        [
            239 as core::ffi::c_int,
            132 as core::ffi::c_int,
            166 as core::ffi::c_int,
            175 as core::ffi::c_int,
            36 as core::ffi::c_int,
            27 as core::ffi::c_int,
            19 as core::ffi::c_int,
            21 as core::ffi::c_int,
            24 as core::ffi::c_int,
            14 as core::ffi::c_int,
            13 as core::ffi::c_int,
            85 as core::ffi::c_int,
            9 as core::ffi::c_int,
            31 as core::ffi::c_int,
            8 as core::ffi::c_int,
            25 as core::ffi::c_int,
        ],
        [
            1022 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            2 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1022 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            2 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1024 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1024 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            309 as core::ffi::c_int,
            25 as core::ffi::c_int,
            79 as core::ffi::c_int,
            59 as core::ffi::c_int,
            25 as core::ffi::c_int,
            80 as core::ffi::c_int,
            34 as core::ffi::c_int,
            53 as core::ffi::c_int,
            61 as core::ffi::c_int,
            25 as core::ffi::c_int,
            49 as core::ffi::c_int,
            23 as core::ffi::c_int,
            43 as core::ffi::c_int,
            64 as core::ffi::c_int,
            36 as core::ffi::c_int,
            59 as core::ffi::c_int,
        ],
        [
            270 as core::ffi::c_int,
            57 as core::ffi::c_int,
            40 as core::ffi::c_int,
            54 as core::ffi::c_int,
            50 as core::ffi::c_int,
            42 as core::ffi::c_int,
            41 as core::ffi::c_int,
            53 as core::ffi::c_int,
            56 as core::ffi::c_int,
            28 as core::ffi::c_int,
            17 as core::ffi::c_int,
            81 as core::ffi::c_int,
            45 as core::ffi::c_int,
            86 as core::ffi::c_int,
            34 as core::ffi::c_int,
            70 as core::ffi::c_int,
        ],
        [
            1005 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            19 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            992 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            32 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1024 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1024 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
    ],
    [
        [
            133 as core::ffi::c_int,
            63 as core::ffi::c_int,
            55 as core::ffi::c_int,
            83 as core::ffi::c_int,
            57 as core::ffi::c_int,
            87 as core::ffi::c_int,
            58 as core::ffi::c_int,
            72 as core::ffi::c_int,
            68 as core::ffi::c_int,
            16 as core::ffi::c_int,
            24 as core::ffi::c_int,
            35 as core::ffi::c_int,
            29 as core::ffi::c_int,
            105 as core::ffi::c_int,
            25 as core::ffi::c_int,
            114 as core::ffi::c_int,
        ],
        [
            131 as core::ffi::c_int,
            75 as core::ffi::c_int,
            74 as core::ffi::c_int,
            60 as core::ffi::c_int,
            71 as core::ffi::c_int,
            77 as core::ffi::c_int,
            65 as core::ffi::c_int,
            66 as core::ffi::c_int,
            73 as core::ffi::c_int,
            33 as core::ffi::c_int,
            21 as core::ffi::c_int,
            79 as core::ffi::c_int,
            20 as core::ffi::c_int,
            83 as core::ffi::c_int,
            18 as core::ffi::c_int,
            78 as core::ffi::c_int,
        ],
        [
            276 as core::ffi::c_int,
            95 as core::ffi::c_int,
            82 as core::ffi::c_int,
            58 as core::ffi::c_int,
            86 as core::ffi::c_int,
            93 as core::ffi::c_int,
            63 as core::ffi::c_int,
            60 as core::ffi::c_int,
            64 as core::ffi::c_int,
            17 as core::ffi::c_int,
            38 as core::ffi::c_int,
            92 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1006 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            18 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1024 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            147 as core::ffi::c_int,
            49 as core::ffi::c_int,
            75 as core::ffi::c_int,
            78 as core::ffi::c_int,
            50 as core::ffi::c_int,
            97 as core::ffi::c_int,
            60 as core::ffi::c_int,
            67 as core::ffi::c_int,
            76 as core::ffi::c_int,
            17 as core::ffi::c_int,
            42 as core::ffi::c_int,
            35 as core::ffi::c_int,
            31 as core::ffi::c_int,
            93 as core::ffi::c_int,
            27 as core::ffi::c_int,
            80 as core::ffi::c_int,
        ],
        [
            157 as core::ffi::c_int,
            49 as core::ffi::c_int,
            58 as core::ffi::c_int,
            75 as core::ffi::c_int,
            61 as core::ffi::c_int,
            52 as core::ffi::c_int,
            56 as core::ffi::c_int,
            67 as core::ffi::c_int,
            69 as core::ffi::c_int,
            12 as core::ffi::c_int,
            15 as core::ffi::c_int,
            79 as core::ffi::c_int,
            24 as core::ffi::c_int,
            119 as core::ffi::c_int,
            11 as core::ffi::c_int,
            120 as core::ffi::c_int,
        ],
        [
            178 as core::ffi::c_int,
            69 as core::ffi::c_int,
            83 as core::ffi::c_int,
            77 as core::ffi::c_int,
            69 as core::ffi::c_int,
            85 as core::ffi::c_int,
            72 as core::ffi::c_int,
            77 as core::ffi::c_int,
            77 as core::ffi::c_int,
            20 as core::ffi::c_int,
            35 as core::ffi::c_int,
            40 as core::ffi::c_int,
            25 as core::ffi::c_int,
            48 as core::ffi::c_int,
            23 as core::ffi::c_int,
            46 as core::ffi::c_int,
        ],
        [
            174 as core::ffi::c_int,
            55 as core::ffi::c_int,
            64 as core::ffi::c_int,
            57 as core::ffi::c_int,
            73 as core::ffi::c_int,
            68 as core::ffi::c_int,
            62 as core::ffi::c_int,
            61 as core::ffi::c_int,
            75 as core::ffi::c_int,
            15 as core::ffi::c_int,
            12 as core::ffi::c_int,
            90 as core::ffi::c_int,
            17 as core::ffi::c_int,
            99 as core::ffi::c_int,
            16 as core::ffi::c_int,
            86 as core::ffi::c_int,
        ],
        [
            1008 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            16 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1018 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            6 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1024 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1024 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            266 as core::ffi::c_int,
            31 as core::ffi::c_int,
            63 as core::ffi::c_int,
            64 as core::ffi::c_int,
            21 as core::ffi::c_int,
            52 as core::ffi::c_int,
            39 as core::ffi::c_int,
            54 as core::ffi::c_int,
            63 as core::ffi::c_int,
            30 as core::ffi::c_int,
            52 as core::ffi::c_int,
            31 as core::ffi::c_int,
            48 as core::ffi::c_int,
            89 as core::ffi::c_int,
            46 as core::ffi::c_int,
            75 as core::ffi::c_int,
        ],
        [
            272 as core::ffi::c_int,
            26 as core::ffi::c_int,
            32 as core::ffi::c_int,
            44 as core::ffi::c_int,
            29 as core::ffi::c_int,
            31 as core::ffi::c_int,
            32 as core::ffi::c_int,
            53 as core::ffi::c_int,
            51 as core::ffi::c_int,
            13 as core::ffi::c_int,
            13 as core::ffi::c_int,
            88 as core::ffi::c_int,
            22 as core::ffi::c_int,
            153 as core::ffi::c_int,
            16 as core::ffi::c_int,
            149 as core::ffi::c_int,
        ],
        [
            923 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            101 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            969 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            55 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1024 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1024 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
    ],
    [
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
        [
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
            64 as core::ffi::c_int,
        ],
    ],
    [
        [
            158 as core::ffi::c_int,
            92 as core::ffi::c_int,
            125 as core::ffi::c_int,
            298 as core::ffi::c_int,
            12 as core::ffi::c_int,
            15 as core::ffi::c_int,
            20 as core::ffi::c_int,
            29 as core::ffi::c_int,
            31 as core::ffi::c_int,
            12 as core::ffi::c_int,
            29 as core::ffi::c_int,
            67 as core::ffi::c_int,
            34 as core::ffi::c_int,
            44 as core::ffi::c_int,
            23 as core::ffi::c_int,
            35 as core::ffi::c_int,
        ],
        [
            147 as core::ffi::c_int,
            94 as core::ffi::c_int,
            103 as core::ffi::c_int,
            123 as core::ffi::c_int,
            45 as core::ffi::c_int,
            48 as core::ffi::c_int,
            38 as core::ffi::c_int,
            41 as core::ffi::c_int,
            46 as core::ffi::c_int,
            48 as core::ffi::c_int,
            37 as core::ffi::c_int,
            78 as core::ffi::c_int,
            33 as core::ffi::c_int,
            63 as core::ffi::c_int,
            27 as core::ffi::c_int,
            53 as core::ffi::c_int,
        ],
        [
            268 as core::ffi::c_int,
            126 as core::ffi::c_int,
            125 as core::ffi::c_int,
            136 as core::ffi::c_int,
            54 as core::ffi::c_int,
            53 as core::ffi::c_int,
            31 as core::ffi::c_int,
            38 as core::ffi::c_int,
            38 as core::ffi::c_int,
            33 as core::ffi::c_int,
            35 as core::ffi::c_int,
            87 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1018 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            6 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1024 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            159 as core::ffi::c_int,
            72 as core::ffi::c_int,
            103 as core::ffi::c_int,
            194 as core::ffi::c_int,
            20 as core::ffi::c_int,
            35 as core::ffi::c_int,
            37 as core::ffi::c_int,
            50 as core::ffi::c_int,
            56 as core::ffi::c_int,
            21 as core::ffi::c_int,
            39 as core::ffi::c_int,
            40 as core::ffi::c_int,
            51 as core::ffi::c_int,
            61 as core::ffi::c_int,
            38 as core::ffi::c_int,
            48 as core::ffi::c_int,
        ],
        [
            259 as core::ffi::c_int,
            86 as core::ffi::c_int,
            95 as core::ffi::c_int,
            188 as core::ffi::c_int,
            32 as core::ffi::c_int,
            20 as core::ffi::c_int,
            25 as core::ffi::c_int,
            34 as core::ffi::c_int,
            37 as core::ffi::c_int,
            13 as core::ffi::c_int,
            12 as core::ffi::c_int,
            85 as core::ffi::c_int,
            25 as core::ffi::c_int,
            53 as core::ffi::c_int,
            17 as core::ffi::c_int,
            43 as core::ffi::c_int,
        ],
        [
            189 as core::ffi::c_int,
            99 as core::ffi::c_int,
            113 as core::ffi::c_int,
            123 as core::ffi::c_int,
            45 as core::ffi::c_int,
            59 as core::ffi::c_int,
            37 as core::ffi::c_int,
            46 as core::ffi::c_int,
            48 as core::ffi::c_int,
            44 as core::ffi::c_int,
            39 as core::ffi::c_int,
            41 as core::ffi::c_int,
            31 as core::ffi::c_int,
            47 as core::ffi::c_int,
            26 as core::ffi::c_int,
            37 as core::ffi::c_int,
        ],
        [
            175 as core::ffi::c_int,
            110 as core::ffi::c_int,
            113 as core::ffi::c_int,
            128 as core::ffi::c_int,
            58 as core::ffi::c_int,
            38 as core::ffi::c_int,
            33 as core::ffi::c_int,
            33 as core::ffi::c_int,
            43 as core::ffi::c_int,
            29 as core::ffi::c_int,
            13 as core::ffi::c_int,
            100 as core::ffi::c_int,
            14 as core::ffi::c_int,
            68 as core::ffi::c_int,
            12 as core::ffi::c_int,
            57 as core::ffi::c_int,
        ],
        [
            1017 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            7 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1019 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            5 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1024 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1024 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            208 as core::ffi::c_int,
            22 as core::ffi::c_int,
            84 as core::ffi::c_int,
            101 as core::ffi::c_int,
            21 as core::ffi::c_int,
            59 as core::ffi::c_int,
            44 as core::ffi::c_int,
            70 as core::ffi::c_int,
            90 as core::ffi::c_int,
            25 as core::ffi::c_int,
            59 as core::ffi::c_int,
            13 as core::ffi::c_int,
            64 as core::ffi::c_int,
            67 as core::ffi::c_int,
            49 as core::ffi::c_int,
            48 as core::ffi::c_int,
        ],
        [
            277 as core::ffi::c_int,
            52 as core::ffi::c_int,
            32 as core::ffi::c_int,
            63 as core::ffi::c_int,
            43 as core::ffi::c_int,
            26 as core::ffi::c_int,
            33 as core::ffi::c_int,
            48 as core::ffi::c_int,
            54 as core::ffi::c_int,
            11 as core::ffi::c_int,
            6 as core::ffi::c_int,
            130 as core::ffi::c_int,
            18 as core::ffi::c_int,
            119 as core::ffi::c_int,
            11 as core::ffi::c_int,
            101 as core::ffi::c_int,
        ],
        [
            963 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            61 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            979 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            45 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1024 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
        [
            1024 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        ],
    ],
];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_default_obmc_probs")]
pub static mut default_obmc_probs: [[core::ffi::c_int; 22]; 7] = [
    [
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
    ],
    [
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        106 as core::ffi::c_int,
        90 as core::ffi::c_int,
        90 as core::ffi::c_int,
        97 as core::ffi::c_int,
        67 as core::ffi::c_int,
        59 as core::ffi::c_int,
        70 as core::ffi::c_int,
        28 as core::ffi::c_int,
        30 as core::ffi::c_int,
        38 as core::ffi::c_int,
        16 as core::ffi::c_int,
        16 as core::ffi::c_int,
        16 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        44 as core::ffi::c_int,
        50 as core::ffi::c_int,
        26 as core::ffi::c_int,
        25 as core::ffi::c_int,
    ],
    [
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
    ],
    [
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        98 as core::ffi::c_int,
        93 as core::ffi::c_int,
        97 as core::ffi::c_int,
        68 as core::ffi::c_int,
        82 as core::ffi::c_int,
        85 as core::ffi::c_int,
        33 as core::ffi::c_int,
        30 as core::ffi::c_int,
        33 as core::ffi::c_int,
        16 as core::ffi::c_int,
        16 as core::ffi::c_int,
        16 as core::ffi::c_int,
        16 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        43 as core::ffi::c_int,
        37 as core::ffi::c_int,
        26 as core::ffi::c_int,
        16 as core::ffi::c_int,
    ],
    [
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        91 as core::ffi::c_int,
        80 as core::ffi::c_int,
        76 as core::ffi::c_int,
        78 as core::ffi::c_int,
        55 as core::ffi::c_int,
        49 as core::ffi::c_int,
        24 as core::ffi::c_int,
        16 as core::ffi::c_int,
        16 as core::ffi::c_int,
        16 as core::ffi::c_int,
        16 as core::ffi::c_int,
        16 as core::ffi::c_int,
        16 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        29 as core::ffi::c_int,
        45 as core::ffi::c_int,
        16 as core::ffi::c_int,
        38 as core::ffi::c_int,
    ],
    [
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
    ],
    [
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        103 as core::ffi::c_int,
        89 as core::ffi::c_int,
        89 as core::ffi::c_int,
        89 as core::ffi::c_int,
        62 as core::ffi::c_int,
        63 as core::ffi::c_int,
        76 as core::ffi::c_int,
        34 as core::ffi::c_int,
        35 as core::ffi::c_int,
        32 as core::ffi::c_int,
        19 as core::ffi::c_int,
        16 as core::ffi::c_int,
        16 as core::ffi::c_int,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        49 as core::ffi::c_int,
        55 as core::ffi::c_int,
        29 as core::ffi::c_int,
        19 as core::ffi::c_int,
    ],
];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_default_warped_probs")]
pub static mut default_warped_probs: [core::ffi::c_int; 7] = [
    64 as core::ffi::c_int,
    64 as core::ffi::c_int,
    64 as core::ffi::c_int,
    64 as core::ffi::c_int,
    64 as core::ffi::c_int,
    64 as core::ffi::c_int,
    64 as core::ffi::c_int,
];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_default_switchable_interp_probs")]
pub static mut default_switchable_interp_probs: [[[core::ffi::c_int; 3]; 16]; 7] = [
    [
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
    ],
    [
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
    ],
    [
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
    ],
    [
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
    ],
    [
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
    ],
    [
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
    ],
    [
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
        [512 as core::ffi::c_int, 512 as core::ffi::c_int, 512 as core::ffi::c_int],
    ],
];
unsafe extern "C-unwind" fn configure_static_seg_features(mut cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let rc: *const RATE_CONTROL = &raw mut (*cpi).rc;
    let seg: *mut segmentation = &raw mut (*cm).seg;
    let mut avg_q: core::ffi::c_double = 0.;
    avg_q = (*(*cpi).ppi).p_rc.avg_q;
    let mut high_q: core::ffi::c_int = (avg_q > 48.0f64) as core::ffi::c_int;
    let mut qi_delta: core::ffi::c_int = 0;
    if (*cm).current_frame.frame_type as core::ffi::c_int
        == KEY_FRAME as core::ffi::c_int
    {
        memset(
            (*cpi).enc_seg.map as *mut core::ffi::c_void,
            0 as core::ffi::c_int,
            ((*cm).mi_params.mi_rows * (*cm).mi_params.mi_cols) as size_t,
        );
        (*seg).update_map = 0 as uint8_t;
        (*seg).update_data = 0 as uint8_t;
        av1_disable_segmentation(seg);
        av1_clearall_segfeatures(seg);
    } else if (*cpi).refresh_frame.alt_ref_frame {
        memset(
            (*cpi).enc_seg.map as *mut core::ffi::c_void,
            0 as core::ffi::c_int,
            ((*cm).mi_params.mi_rows * (*cm).mi_params.mi_cols) as size_t,
        );
        (*seg).update_map = 0 as uint8_t;
        (*seg).update_data = 0 as uint8_t;
        av1_disable_segmentation(seg);
        av1_clearall_segfeatures(seg);
        if (*seg).enabled != 0 {
            (*seg).update_map = 1 as uint8_t;
            (*seg).update_data = 1 as uint8_t;
            qi_delta = av1_compute_qdelta(
                rc,
                avg_q,
                avg_q * 0.875f64,
                (*(*cm).seq_params).bit_depth,
            );
            av1_set_segdata(
                seg,
                1 as core::ffi::c_int,
                SEG_LVL_ALT_Q as core::ffi::c_int as SEG_LVL_FEATURES,
                qi_delta - 2 as core::ffi::c_int,
            );
            av1_set_segdata(
                seg,
                1 as core::ffi::c_int,
                SEG_LVL_ALT_LF_Y_H as core::ffi::c_int as SEG_LVL_FEATURES,
                -(2 as core::ffi::c_int),
            );
            av1_set_segdata(
                seg,
                1 as core::ffi::c_int,
                SEG_LVL_ALT_LF_Y_V as core::ffi::c_int as SEG_LVL_FEATURES,
                -(2 as core::ffi::c_int),
            );
            av1_set_segdata(
                seg,
                1 as core::ffi::c_int,
                SEG_LVL_ALT_LF_U as core::ffi::c_int as SEG_LVL_FEATURES,
                -(2 as core::ffi::c_int),
            );
            av1_set_segdata(
                seg,
                1 as core::ffi::c_int,
                SEG_LVL_ALT_LF_V as core::ffi::c_int as SEG_LVL_FEATURES,
                -(2 as core::ffi::c_int),
            );
            av1_enable_segfeature(
                seg,
                1 as core::ffi::c_int,
                SEG_LVL_ALT_LF_Y_H as core::ffi::c_int as SEG_LVL_FEATURES,
            );
            av1_enable_segfeature(
                seg,
                1 as core::ffi::c_int,
                SEG_LVL_ALT_LF_Y_V as core::ffi::c_int as SEG_LVL_FEATURES,
            );
            av1_enable_segfeature(
                seg,
                1 as core::ffi::c_int,
                SEG_LVL_ALT_LF_U as core::ffi::c_int as SEG_LVL_FEATURES,
            );
            av1_enable_segfeature(
                seg,
                1 as core::ffi::c_int,
                SEG_LVL_ALT_LF_V as core::ffi::c_int as SEG_LVL_FEATURES,
            );
            av1_enable_segfeature(
                seg,
                1 as core::ffi::c_int,
                SEG_LVL_ALT_Q as core::ffi::c_int as SEG_LVL_FEATURES,
            );
        }
    } else if (*seg).enabled != 0 {
        if (*rc).frames_since_golden == 0 as core::ffi::c_int {
            av1_disable_segmentation(seg);
            memset(
                (*cpi).enc_seg.map as *mut core::ffi::c_void,
                0 as core::ffi::c_int,
                ((*cm).mi_params.mi_rows * (*cm).mi_params.mi_cols) as size_t,
            );
            (*seg).update_map = 0 as uint8_t;
            (*seg).update_data = 0 as uint8_t;
            av1_clearall_segfeatures(seg);
        } else if (*rc).is_src_frame_alt_ref != 0 {
            av1_enable_segfeature(
                seg,
                0 as core::ffi::c_int,
                SEG_LVL_REF_FRAME as core::ffi::c_int as SEG_LVL_FEATURES,
            );
            av1_enable_segfeature(
                seg,
                1 as core::ffi::c_int,
                SEG_LVL_REF_FRAME as core::ffi::c_int as SEG_LVL_FEATURES,
            );
            av1_clear_segdata(
                seg,
                0 as core::ffi::c_int,
                SEG_LVL_REF_FRAME as core::ffi::c_int as SEG_LVL_FEATURES,
            );
            av1_set_segdata(
                seg,
                0 as core::ffi::c_int,
                SEG_LVL_REF_FRAME as core::ffi::c_int as SEG_LVL_FEATURES,
                ALTREF_FRAME as core::ffi::c_int,
            );
            av1_clear_segdata(
                seg,
                1 as core::ffi::c_int,
                SEG_LVL_REF_FRAME as core::ffi::c_int as SEG_LVL_FEATURES,
            );
            av1_set_segdata(
                seg,
                1 as core::ffi::c_int,
                SEG_LVL_REF_FRAME as core::ffi::c_int as SEG_LVL_FEATURES,
                ALTREF_FRAME as core::ffi::c_int,
            );
            if high_q != 0 {
                av1_enable_segfeature(
                    seg,
                    0 as core::ffi::c_int,
                    SEG_LVL_SKIP as core::ffi::c_int as SEG_LVL_FEATURES,
                );
                av1_enable_segfeature(
                    seg,
                    1 as core::ffi::c_int,
                    SEG_LVL_SKIP as core::ffi::c_int as SEG_LVL_FEATURES,
                );
            }
            (*seg).update_data = 1 as uint8_t;
        } else {
            (*seg).update_map = 0 as uint8_t;
            (*seg).update_data = 0 as uint8_t;
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_apply_roi_map")]
pub unsafe extern "C-unwind" fn av1_apply_roi_map(mut cpi: *mut AV1_COMP) {
    let mut cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let seg: *mut segmentation = &raw mut (*cm).seg;
    let seg_map: *mut core::ffi::c_uchar = (*cpi).enc_seg.map as *mut core::ffi::c_uchar;
    let mut roi: *mut aom_roi_map_t = &raw mut (*cpi).roi;
    let mut delta_q: *const core::ffi::c_int = ((*roi).delta_q).as_mut_ptr();
    let mut delta_lf: *const core::ffi::c_int = ((*roi).delta_lf).as_mut_ptr();
    let mut skip: *const core::ffi::c_int = ((*roi).skip).as_mut_ptr();
    let mut ref_frame: [core::ffi::c_int; 8] = [0; 8];
    let mut internal_delta_q: [core::ffi::c_int; 8] = [0; 8];
    let mut skip_enabled: core::ffi::c_int = 0 as core::ffi::c_int;
    let mut qindex: core::ffi::c_int = (*cm).quant_params.base_qindex;
    if (*roi).enabled == 0 || (*cpi).active_map.enabled != 0
        || (*cpi).oxcf.speed < 7 as core::ffi::c_int
        || (*cpi).oxcf.mode as core::ffi::c_int != REALTIME as core::ffi::c_int
    {
        (*roi).enabled = 0 as uint8_t;
        (*roi).delta_qp_enabled = 0 as core::ffi::c_int;
        (*roi).reference_enabled = 0 as core::ffi::c_int;
        return;
    }
    memcpy(
        &raw mut ref_frame as *mut [core::ffi::c_int; 8] as *mut core::ffi::c_void,
        ((*roi).ref_frame).as_mut_ptr() as *const core::ffi::c_void,
        ::core::mem::size_of::<[core::ffi::c_int; 8]>() as size_t,
    );
    (*roi).reference_enabled = 0 as core::ffi::c_int;
    (*roi).delta_qp_enabled = 0 as core::ffi::c_int;
    av1_enable_segmentation(seg);
    av1_clearall_segfeatures(seg);
    memcpy(
        seg_map as *mut core::ffi::c_void,
        (*roi).roi_map as *const core::ffi::c_void,
        ((*cm).mi_params.mi_rows * (*cm).mi_params.mi_cols) as size_t,
    );
    let mut i: core::ffi::c_int = 0 as core::ffi::c_int;
    while i < MAX_SEGMENTS {
        av1_disable_segfeature(
            seg,
            i,
            SEG_LVL_ALT_Q as core::ffi::c_int as SEG_LVL_FEATURES,
        );
        av1_disable_segfeature(
            seg,
            i,
            SEG_LVL_SKIP as core::ffi::c_int as SEG_LVL_FEATURES,
        );
        av1_disable_segfeature(
            seg,
            i,
            SEG_LVL_REF_FRAME as core::ffi::c_int as SEG_LVL_FEATURES,
        );
        av1_disable_segfeature(
            seg,
            i,
            SEG_LVL_ALT_LF_Y_H as core::ffi::c_int as SEG_LVL_FEATURES,
        );
        av1_disable_segfeature(
            seg,
            i,
            SEG_LVL_ALT_LF_Y_V as core::ffi::c_int as SEG_LVL_FEATURES,
        );
        av1_disable_segfeature(
            seg,
            i,
            SEG_LVL_ALT_LF_U as core::ffi::c_int as SEG_LVL_FEATURES,
        );
        av1_disable_segfeature(
            seg,
            i,
            SEG_LVL_ALT_LF_V as core::ffi::c_int as SEG_LVL_FEATURES,
        );
        internal_delta_q[i as usize] = av1_quantizer_to_qindex(
            abs(*delta_q.offset(i as isize)),
        );
        if *delta_q.offset(i as isize) < 0 as core::ffi::c_int {
            internal_delta_q[i as usize] = -internal_delta_q[i as usize];
        }
        if qindex + internal_delta_q[i as usize] <= (*cpi).rc.best_quality {
            internal_delta_q[i as usize] = (if 1 as core::ffi::c_int
                > (*cpi).rc.best_quality
            {
                1 as core::ffi::c_int
            } else {
                (*cpi).rc.best_quality
            }) - qindex;
        }
        if qindex + internal_delta_q[i as usize] > (*cpi).rc.worst_quality {
            internal_delta_q[i as usize] = (*cpi).rc.worst_quality
                - (*cm).quant_params.base_qindex;
        }
        if internal_delta_q[i as usize] != 0 as core::ffi::c_int {
            av1_enable_segfeature(
                seg,
                i,
                SEG_LVL_ALT_Q as core::ffi::c_int as SEG_LVL_FEATURES,
            );
            av1_set_segdata(
                seg,
                i,
                SEG_LVL_ALT_Q as core::ffi::c_int as SEG_LVL_FEATURES,
                internal_delta_q[i as usize],
            );
            (*roi).delta_qp_enabled = 1 as core::ffi::c_int;
            qindex = (*cm).quant_params.base_qindex + internal_delta_q[i as usize];
        }
        if *delta_lf.offset(i as isize) != 0 as core::ffi::c_int {
            return;
        }
        if *skip.offset(i as isize) != 0 as core::ffi::c_int
            && frame_is_intra_only(cm) == 0
        {
            av1_enable_segfeature(
                seg,
                i,
                SEG_LVL_SKIP as core::ffi::c_int as SEG_LVL_FEATURES,
            );
            av1_enable_segfeature(
                seg,
                i,
                SEG_LVL_ALT_LF_Y_H as core::ffi::c_int as SEG_LVL_FEATURES,
            );
            av1_enable_segfeature(
                seg,
                i,
                SEG_LVL_ALT_LF_Y_V as core::ffi::c_int as SEG_LVL_FEATURES,
            );
            av1_enable_segfeature(
                seg,
                i,
                SEG_LVL_ALT_LF_U as core::ffi::c_int as SEG_LVL_FEATURES,
            );
            av1_enable_segfeature(
                seg,
                i,
                SEG_LVL_ALT_LF_V as core::ffi::c_int as SEG_LVL_FEATURES,
            );
            av1_set_segdata(
                seg,
                i,
                SEG_LVL_ALT_LF_Y_H as core::ffi::c_int as SEG_LVL_FEATURES,
                -MAX_LOOP_FILTER,
            );
            av1_set_segdata(
                seg,
                i,
                SEG_LVL_ALT_LF_Y_V as core::ffi::c_int as SEG_LVL_FEATURES,
                -MAX_LOOP_FILTER,
            );
            av1_set_segdata(
                seg,
                i,
                SEG_LVL_ALT_LF_U as core::ffi::c_int as SEG_LVL_FEATURES,
                -MAX_LOOP_FILTER,
            );
            av1_set_segdata(
                seg,
                i,
                SEG_LVL_ALT_LF_V as core::ffi::c_int as SEG_LVL_FEATURES,
                -MAX_LOOP_FILTER,
            );
            skip_enabled = 1 as core::ffi::c_int;
        }
        if ref_frame[i as usize] >= 0 as core::ffi::c_int && frame_is_intra_only(cm) == 0
        {
            if ref_frame[i as usize] == LAST_FRAME as core::ffi::c_int
                && (*cpi).ref_frame_flags & AOM_LAST_FLAG as core::ffi::c_int != 0
                || ref_frame[i as usize] == GOLDEN_FRAME as core::ffi::c_int
                    && (*cpi).ref_frame_flags & AOM_GOLD_FLAG as core::ffi::c_int != 0
                || ref_frame[i as usize] == ALTREF_FRAME as core::ffi::c_int
                    && (*cpi).ref_frame_flags & AOM_ALT_FLAG as core::ffi::c_int != 0
            {
                av1_enable_segfeature(
                    seg,
                    i,
                    SEG_LVL_REF_FRAME as core::ffi::c_int as SEG_LVL_FEATURES,
                );
                av1_set_segdata(
                    seg,
                    i,
                    SEG_LVL_REF_FRAME as core::ffi::c_int as SEG_LVL_FEATURES,
                    ref_frame[i as usize],
                );
                (*roi).reference_enabled = 1 as core::ffi::c_int;
            }
        }
        i += 1;
    }
    if (*roi).delta_qp_enabled != 0 || skip_enabled != 0 || (*roi).reference_enabled != 0
    {
        (*roi).enabled = 1 as uint8_t;
        if (*roi).delta_qp_enabled != 0 {
            (*roi).rdmult_delta_qp = av1_compute_rd_mult(
                qindex,
                (*(*cm).seq_params).bit_depth,
                (*(*cpi).ppi).gf_group.update_type[(*cpi).gf_frame_index as usize],
                0 as core::ffi::c_int,
                15 as core::ffi::c_int,
                INTER_FRAME as core::ffi::c_int as FRAME_TYPE,
                (*cpi).oxcf.q_cfg.use_fixed_qp_offsets,
                is_stat_consumption_stage(cpi),
                (*cpi).oxcf.tune_cfg.tuning,
                (*cpi).oxcf.mode,
            );
        }
    } else {
        av1_disable_segmentation(seg);
        (*roi).enabled = 0 as uint8_t;
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_apply_active_map")]
pub unsafe extern "C-unwind" fn av1_apply_active_map(mut cpi: *mut AV1_COMP) {
    let seg: *mut segmentation = &raw mut (*cpi).common.seg;
    let seg_map: *mut core::ffi::c_uchar = (*cpi).enc_seg.map as *mut core::ffi::c_uchar;
    let active_map: *const core::ffi::c_uchar = (*cpi).active_map.map;
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(0 as core::ffi::c_int == 0 as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"AM_SEGMENT_ID_ACTIVE == CR_SEGMENT_ID_BASE\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_utils.c\0" as *const u8
                as *const core::ffi::c_char,
            543 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 21],
                [core::ffi::c_char; 21],
            >(*b"av1_apply_active_map\0"))
                .as_ptr(),
        );
    } else {};
    if frame_is_intra_only(&raw mut (*cpi).common) != 0
        || (*cpi).rc.percent_blocks_inactive == 0 as core::ffi::c_int
    {
        (*cpi).active_map.enabled = 0 as core::ffi::c_int;
        (*cpi).active_map.update = 1 as core::ffi::c_int;
    }
    if (*cpi).active_map.update != 0 {
        if (*cpi).active_map.enabled != 0 {
            let num_mis: core::ffi::c_int = (*cpi).common.mi_params.mi_rows
                * (*cpi).common.mi_params.mi_cols;
            memcpy(
                seg_map as *mut core::ffi::c_void,
                active_map as *const core::ffi::c_void,
                (::core::mem::size_of::<core::ffi::c_uchar>() as size_t)
                    .wrapping_mul(num_mis as size_t),
            );
            av1_enable_segmentation(seg);
            av1_enable_segfeature(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_SKIP as core::ffi::c_int as SEG_LVL_FEATURES,
            );
            av1_enable_segfeature(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_Y_H as core::ffi::c_int as SEG_LVL_FEATURES,
            );
            av1_enable_segfeature(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_Y_V as core::ffi::c_int as SEG_LVL_FEATURES,
            );
            av1_enable_segfeature(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_U as core::ffi::c_int as SEG_LVL_FEATURES,
            );
            av1_enable_segfeature(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_V as core::ffi::c_int as SEG_LVL_FEATURES,
            );
            av1_set_segdata(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_Y_H as core::ffi::c_int as SEG_LVL_FEATURES,
                -MAX_LOOP_FILTER,
            );
            av1_set_segdata(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_Y_V as core::ffi::c_int as SEG_LVL_FEATURES,
                -MAX_LOOP_FILTER,
            );
            av1_set_segdata(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_U as core::ffi::c_int as SEG_LVL_FEATURES,
                -MAX_LOOP_FILTER,
            );
            av1_set_segdata(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_V as core::ffi::c_int as SEG_LVL_FEATURES,
                -MAX_LOOP_FILTER,
            );
        } else {
            av1_disable_segfeature(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_SKIP as core::ffi::c_int as SEG_LVL_FEATURES,
            );
            av1_disable_segfeature(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_Y_H as core::ffi::c_int as SEG_LVL_FEATURES,
            );
            av1_disable_segfeature(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_Y_V as core::ffi::c_int as SEG_LVL_FEATURES,
            );
            av1_disable_segfeature(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_U as core::ffi::c_int as SEG_LVL_FEATURES,
            );
            av1_disable_segfeature(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_V as core::ffi::c_int as SEG_LVL_FEATURES,
            );
            if (*seg).enabled != 0 {
                (*seg).update_data = 1 as uint8_t;
                (*seg).update_map = 1 as uint8_t;
            }
        }
        (*cpi).active_map.update = 0 as core::ffi::c_int;
    }
}
unsafe extern "C-unwind" fn process_tpl_stats_frame(mut cpi: *mut AV1_COMP) {
    let gf_group: *mut GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(!((*gf_group).size > 0 as core::ffi::c_int)
            || ((*cpi).gf_frame_index as core::ffi::c_int) < (*gf_group).size)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(gf_group->size > 0, cpi->gf_frame_index < gf_group->size)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_utils.c\0" as *const u8
                as *const core::ffi::c_char,
            593 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 24],
                [core::ffi::c_char; 24],
            >(*b"process_tpl_stats_frame\0"))
                .as_ptr(),
        );
    } else {};
    let tpl_idx: core::ffi::c_int = (*cpi).gf_frame_index as core::ffi::c_int;
    let tpl_data: *mut TplParams = &raw mut (*(*cpi).ppi).tpl_data;
    let mut tpl_frame: *mut TplDepFrame = &raw mut *((*tpl_data).tpl_frame)
        .offset(tpl_idx as isize) as *mut TplDepFrame;
    let mut tpl_stats: *mut TplDepStats = (*tpl_frame).tpl_stats_ptr;
    if (*tpl_frame).is_valid != 0 {
        let mut tpl_stride: core::ffi::c_int = (*tpl_frame).stride;
        let mut intra_cost_base: core::ffi::c_double = 0 as core::ffi::c_int
            as core::ffi::c_double;
        let mut mc_dep_cost_base: core::ffi::c_double = 0 as core::ffi::c_int
            as core::ffi::c_double;
        let mut cbcmp_base: core::ffi::c_double = 1 as core::ffi::c_int
            as core::ffi::c_double;
        let step: core::ffi::c_int = (1 as core::ffi::c_int)
            << (*tpl_data).tpl_stats_block_mis_log2 as core::ffi::c_int;
        let row_step: core::ffi::c_int = step;
        let col_step_sr: core::ffi::c_int = coded_to_superres_mi(
            step,
            (*cm).superres_scale_denominator as core::ffi::c_int,
        ) as core::ffi::c_int;
        let mi_cols_sr: core::ffi::c_int = av1_pixels_to_mi(
            (*cm).superres_upscaled_width,
        ) as core::ffi::c_int;
        let mut row: core::ffi::c_int = 0 as core::ffi::c_int;
        while row < (*cm).mi_params.mi_rows {
            let mut col: core::ffi::c_int = 0 as core::ffi::c_int;
            while col < mi_cols_sr {
                let mut this_stats: *mut TplDepStats = &raw mut *tpl_stats
                    .offset(
                        (av1_tpl_ptr_pos
                            as unsafe extern "C-unwind" fn(
                                core::ffi::c_int,
                                core::ffi::c_int,
                                core::ffi::c_int,
                                uint8_t,
                            ) -> core::ffi::c_int)(
                            row,
                            col,
                            tpl_stride,
                            (*tpl_data).tpl_stats_block_mis_log2,
                        ) as isize,
                    ) as *mut TplDepStats;
                let mut cbcmp: core::ffi::c_double = (*this_stats).srcrf_dist
                    as core::ffi::c_double;
                let mut mc_dep_delta: int64_t = ((*this_stats).mc_dep_rate
                    * (*tpl_frame).base_rdmult as int64_t
                    + ((1 as core::ffi::c_int) << 9 as core::ffi::c_int
                        >> 1 as core::ffi::c_int) as int64_t >> 9 as core::ffi::c_int)
                    + (*this_stats).mc_dep_dist
                        * ((1 as core::ffi::c_int) << RDDIV_BITS) as int64_t;
                let mut dist_scaled: core::ffi::c_double = ((*this_stats).recrf_dist
                    << RDDIV_BITS) as core::ffi::c_double;
                intra_cost_base += log(dist_scaled) * cbcmp;
                mc_dep_cost_base
                    += log(dist_scaled + mc_dep_delta as core::ffi::c_double) * cbcmp;
                cbcmp_base += cbcmp;
                col += col_step_sr;
            }
            row += row_step;
        }
        if mc_dep_cost_base == 0 as core::ffi::c_int as core::ffi::c_double {
            (*tpl_frame).is_valid = 0 as uint8_t;
        } else {
            (*cpi).rd.r0 = exp((intra_cost_base - mc_dep_cost_base) / cbcmp_base);
            if is_frame_tpl_eligible(gf_group, (*cpi).gf_frame_index as uint8_t) != 0 {
                if (*(*cpi).ppi).lap_enabled != 0 {
                    let mut min_boost_factor: core::ffi::c_double = sqrt(
                        (*(*cpi).ppi).p_rc.baseline_gf_interval as core::ffi::c_double,
                    );
                    let gfu_boost: core::ffi::c_int = get_gfu_boost_from_r0_lap(
                        min_boost_factor,
                        MAX_GFUBOOST_FACTOR,
                        (*cpi).rd.r0,
                        (*(*cpi).ppi).p_rc.num_stats_required_for_gfu_boost,
                    ) as core::ffi::c_int;
                    (*(*cpi).ppi).p_rc.gfu_boost = combine_prior_with_tpl_boost(
                        min_boost_factor,
                        MAX_BOOST_COMBINE_FACTOR,
                        (*(*cpi).ppi).p_rc.gfu_boost,
                        gfu_boost,
                        (*(*cpi).ppi).p_rc.num_stats_used_for_gfu_boost,
                    );
                } else {
                    let gfu_boost_0: core::ffi::c_int = (200.0f64
                        * (*(*cpi).ppi).tpl_data.r0_adjust_factor / (*cpi).rd.r0)
                        as core::ffi::c_int;
                    if (*cpi).oxcf.algo_cfg.sharpness == 3 as core::ffi::c_int
                        && (*gf_group).update_type[(*cpi).gf_frame_index as usize]
                            as core::ffi::c_int != KF_UPDATE as core::ffi::c_int
                    {
                        (*(*cpi).ppi).p_rc.gfu_boost = gfu_boost_0;
                        let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
                        let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
                        av1_gop_bit_allocation(
                            cpi,
                            rc,
                            gf_group,
                            ((*rc).frames_since_key == 0 as core::ffi::c_int)
                                as core::ffi::c_int,
                            ((*gf_group).arf_index != -(1 as core::ffi::c_int))
                                as core::ffi::c_int,
                            (*p_rc).gf_group_bits,
                        );
                        av1_setup_target_rate(cpi);
                    } else {
                        (*(*cpi).ppi).p_rc.gfu_boost = combine_prior_with_tpl_boost(
                            MIN_BOOST_COMBINE_FACTOR,
                            MAX_BOOST_COMBINE_FACTOR,
                            (*(*cpi).ppi).p_rc.gfu_boost,
                            gfu_boost_0,
                            (*cpi).rc.frames_to_key,
                        );
                    }
                }
            }
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_set_size_dependent_vars")]
pub unsafe extern "C-unwind" fn av1_set_size_dependent_vars(
    mut cpi: *mut AV1_COMP,
    mut q: *mut core::ffi::c_int,
    mut bottom_index: *mut core::ffi::c_int,
    mut top_index: *mut core::ffi::c_int,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    av1_set_speed_features_framesize_dependent(cpi as *mut AV1_COMP, (*cpi).speed);
    let mut gf_group: *mut GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    if (*cpi).oxcf.algo_cfg.enable_tpl_model as core::ffi::c_int != 0
        && av1_tpl_stats_ready(
            &raw mut (*(*cpi).ppi).tpl_data,
            (*cpi).gf_frame_index as core::ffi::c_int,
        ) != 0
    {
        process_tpl_stats_frame(cpi);
        av1_tpl_rdmult_setup(cpi as *mut AV1_COMP);
    }
    if (*cpi).oxcf.q_cfg.use_fixed_qp_offsets == 2 as core::ffi::c_int
        && (*cpi).oxcf.rc_cfg.mode as core::ffi::c_uint
            == AOM_Q as core::ffi::c_int as core::ffi::c_uint
    {
        *q = (*cpi).oxcf.rc_cfg.cq_level;
        *bottom_index = *q;
        *top_index = *bottom_index;
        (*(*cpi).ppi).p_rc.arf_q = *q;
    } else {
        *q = av1_rc_pick_q_and_bounds(
            cpi as *mut AV1_COMP,
            (*cm).width,
            (*cm).height,
            (*cpi).gf_frame_index as core::ffi::c_int,
            bottom_index,
            top_index,
        );
        if (*cpi).oxcf.rc_cfg.mode as core::ffi::c_uint
            == AOM_CBR as core::ffi::c_int as core::ffi::c_uint
            && (*cpi).rc.force_max_q != 0
        {
            *q = (*cpi).rc.worst_quality;
            (*cpi).rc.force_max_q = 0 as core::ffi::c_int;
        }
        if (*cpi).oxcf.rc_cfg.mode as core::ffi::c_uint
            == AOM_Q as core::ffi::c_int as core::ffi::c_uint
            && (*((*(*cpi).ppi).tpl_data.tpl_frame)
                .offset((*cpi).gf_frame_index as isize))
                .is_valid as core::ffi::c_int != 0
            && is_lossless_requested(&raw mut (*cpi).oxcf.rc_cfg) == 0
        {
            let rc_cfg: *const RateControlCfg = &raw mut (*cpi).oxcf.rc_cfg;
            let tpl_q: core::ffi::c_int = av1_tpl_get_q_index(
                &raw mut (*(*cpi).ppi).tpl_data,
                (*cpi).gf_frame_index as core::ffi::c_int,
                (*cpi).rc.active_worst_quality,
                (*(*cm).seq_params).bit_depth,
            ) as core::ffi::c_int;
            *q = clamp(tpl_q, (*rc_cfg).best_allowed_q, (*rc_cfg).worst_allowed_q);
            *bottom_index = *q;
            *top_index = *bottom_index;
            if (*gf_group).update_type[(*cpi).gf_frame_index as usize]
                as core::ffi::c_int == ARF_UPDATE as core::ffi::c_int
            {
                (*(*cpi).ppi).p_rc.arf_q = *q;
            }
        }
        if (*cpi).oxcf.q_cfg.use_fixed_qp_offsets == 1 as core::ffi::c_int
            && (*cpi).oxcf.rc_cfg.mode as core::ffi::c_uint
                == AOM_Q as core::ffi::c_int as core::ffi::c_uint
        {
            if is_frame_tpl_eligible(gf_group, (*cpi).gf_frame_index as uint8_t) != 0 {
                let qratio_grad: core::ffi::c_double = if (*(*cpi).ppi)
                    .p_rc
                    .baseline_gf_interval > 20 as core::ffi::c_int
                {
                    0.2f64
                } else {
                    0.3f64
                };
                let qstep_ratio: core::ffi::c_double = 0.2f64
                    + (1.0f64
                        - (*cpi).rc.active_worst_quality as core::ffi::c_double
                            / MAXQ as core::ffi::c_double) * qratio_grad;
                *q = av1_get_q_index_from_qstep_ratio(
                    (*cpi).rc.active_worst_quality,
                    qstep_ratio,
                    (*(*cm).seq_params).bit_depth,
                );
                *bottom_index = *q;
                *top_index = *bottom_index;
                if (*gf_group).update_type[(*cpi).gf_frame_index as usize]
                    as core::ffi::c_int == ARF_UPDATE as core::ffi::c_int
                    || (*gf_group).update_type[(*cpi).gf_frame_index as usize]
                        as core::ffi::c_int == KF_UPDATE as core::ffi::c_int
                    || (*gf_group).update_type[(*cpi).gf_frame_index as usize]
                        as core::ffi::c_int == GF_UPDATE as core::ffi::c_int
                {
                    (*(*cpi).ppi).p_rc.arf_q = *q;
                }
            } else if (*gf_group).layer_depth[(*cpi).gf_frame_index as usize]
                < (*gf_group).max_layer_depth
            {
                let mut this_height: core::ffi::c_int = (*gf_group)
                    .layer_depth[(*cpi).gf_frame_index as usize];
                let mut arf_q: core::ffi::c_int = (*(*cpi).ppi).p_rc.arf_q;
                while this_height > 1 as core::ffi::c_int {
                    arf_q = (arf_q + (*cpi).oxcf.rc_cfg.cq_level + 1 as core::ffi::c_int)
                        / 2 as core::ffi::c_int;
                    this_height -= 1;
                }
                *q = arf_q;
                *bottom_index = *q;
                *top_index = *bottom_index;
            }
        }
    }
    if is_stat_consumption_stage_twopass(cpi) != 0
        && (*cpi).sf.hl_sf.static_segmentation != 0
    {
        configure_static_seg_features(cpi);
    }
    if (*cpi).oxcf.rc_cfg.force_max_q != 0
        || (*cpi).oxcf.rc_cfg.over_shoot_pct == 0 as core::ffi::c_int
    {
        *top_index = MAXQ;
    }
    if (*cpi).oxcf.rc_cfg.under_shoot_pct == 0 as core::ffi::c_int {
        *bottom_index = MINQ;
    }
}
unsafe extern "C-unwind" fn reset_film_grain_chroma_params(mut pars: *mut aom_film_grain_t) {
    (*pars).num_cr_points = 0 as core::ffi::c_int;
    (*pars).cr_mult = 0 as core::ffi::c_int;
    (*pars).cr_luma_mult = 0 as core::ffi::c_int;
    memset(
        ((*pars).scaling_points_cr).as_mut_ptr() as *mut core::ffi::c_void,
        0 as core::ffi::c_int,
        ::core::mem::size_of::<[[core::ffi::c_int; 2]; 10]>() as size_t,
    );
    memset(
        ((*pars).ar_coeffs_cr).as_mut_ptr() as *mut core::ffi::c_void,
        0 as core::ffi::c_int,
        ::core::mem::size_of::<[core::ffi::c_int; 25]>() as size_t,
    );
    (*pars).num_cb_points = 0 as core::ffi::c_int;
    (*pars).cb_mult = 0 as core::ffi::c_int;
    (*pars).cb_luma_mult = 0 as core::ffi::c_int;
    (*pars).chroma_scaling_from_luma = 0 as core::ffi::c_int;
    memset(
        ((*pars).scaling_points_cb).as_mut_ptr() as *mut core::ffi::c_void,
        0 as core::ffi::c_int,
        ::core::mem::size_of::<[[core::ffi::c_int; 2]; 10]>() as size_t,
    );
    memset(
        ((*pars).ar_coeffs_cb).as_mut_ptr() as *mut core::ffi::c_void,
        0 as core::ffi::c_int,
        ::core::mem::size_of::<[core::ffi::c_int; 25]>() as size_t,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_update_film_grain_parameters_seq")]
pub unsafe extern "C-unwind" fn av1_update_film_grain_parameters_seq(
    mut ppi: *mut AV1_PRIMARY,
    mut oxcf: *const AV1EncoderConfig,
) {
    let seq_params: *mut SequenceHeader = &raw mut (*ppi).seq_params;
    let tune_cfg: *const TuneCfg = &(*oxcf).tune_cfg;
    if (*tune_cfg).film_grain_test_vector != 0
        || !((*tune_cfg).film_grain_table_filename).is_null()
        || (*tune_cfg).content as core::ffi::c_uint
            == AOM_CONTENT_FILM as core::ffi::c_int as core::ffi::c_uint
    {
        (*seq_params).film_grain_params_present = 1 as uint8_t;
    } else {
        (*seq_params).film_grain_params_present = ((*oxcf).noise_level
            > 0 as core::ffi::c_int as core::ffi::c_float) as core::ffi::c_int
            as uint8_t;
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_update_film_grain_parameters")]
pub unsafe extern "C-unwind" fn av1_update_film_grain_parameters(
    mut cpi: *mut AV1_COMP,
    mut oxcf: *const AV1EncoderConfig,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let tune_cfg: *const TuneCfg = &(*oxcf).tune_cfg;
    if !((*cpi).film_grain_table).is_null() {
        aom_film_grain_table_free((*cpi).film_grain_table);
        aom_free((*cpi).film_grain_table as *mut core::ffi::c_void);
        (*cpi).film_grain_table = 0 as *mut aom_film_grain_table_t;
    }
    if (*tune_cfg).film_grain_test_vector != 0 {
        if (*cm).current_frame.frame_type as core::ffi::c_int
            == KEY_FRAME as core::ffi::c_int
        {
            (*cm).film_grain_params = film_grain_test_vectors[((*tune_cfg)
                .film_grain_test_vector - 1 as core::ffi::c_int) as usize];
            if (*oxcf).tool_cfg.enable_monochrome {
                reset_film_grain_chroma_params(&raw mut (*cm).film_grain_params);
            }
            (*cm).film_grain_params.bit_depth = (*(*cm).seq_params).bit_depth
                as core::ffi::c_uint;
            if (*(*cm).seq_params).color_range == AOM_CR_FULL_RANGE as core::ffi::c_int {
                (*cm).film_grain_params.clip_to_restricted_range = 0 as core::ffi::c_int;
            }
        }
    } else if !((*tune_cfg).film_grain_table_filename).is_null() {
        if cfg!(debug_assertions) as core::ffi::c_int != 0
            && (*(*cm).error).setjmp == 0
        {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_utils.c\0" as *const u8
                    as *const core::ffi::c_char,
                816 as core::ffi::c_uint,
                (::core::mem::transmute::<
                    [u8; 33],
                    [core::ffi::c_char; 33],
                >(*b"av1_update_film_grain_parameters\0"))
                    .as_ptr(),
            );
        } else {};
        (*cpi).film_grain_table = aom_calloc(
            1 as size_t,
            ::core::mem::size_of::<aom_film_grain_table_t>() as size_t,
        ) as *mut aom_film_grain_table_t;
        if ((*cpi).film_grain_table).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cpi->film_grain_table at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encoder_utils.c\0" as *const u8
                        as *const core::ffi::c_char,
                    816 as core::ffi::c_int,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cpi->film_grain_table\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        aom_film_grain_table_read(
            (*cpi).film_grain_table,
            (*tune_cfg).film_grain_table_filename,
            (*cm).error,
        );
    } else if (*tune_cfg).content as core::ffi::c_uint
        == AOM_CONTENT_FILM as core::ffi::c_int as core::ffi::c_uint
    {
        (*cm).film_grain_params.bit_depth = (*(*cm).seq_params).bit_depth
            as core::ffi::c_uint;
        if (*oxcf).tool_cfg.enable_monochrome {
            reset_film_grain_chroma_params(&raw mut (*cm).film_grain_params);
        }
        if (*(*cm).seq_params).color_range == AOM_CR_FULL_RANGE as core::ffi::c_int {
            (*cm).film_grain_params.clip_to_restricted_range = 0 as core::ffi::c_int;
        }
    } else {
        memset(
            &raw mut (*cm).film_grain_params as *mut aom_film_grain_t
                as *mut core::ffi::c_void,
            0 as core::ffi::c_int,
            ::core::mem::size_of::<aom_film_grain_t>() as size_t,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_scale_references")]
pub unsafe extern "C-unwind" fn av1_scale_references(
    mut cpi: *mut AV1_COMP,
    filter: InterpFilter,
    phase: core::ffi::c_int,
    use_optimized_scaler: core::ffi::c_int,
) {
    let mut cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let num_planes: core::ffi::c_int = av1_num_planes(cm) as core::ffi::c_int;
    let mut ref_frame: MV_REFERENCE_FRAME = 0;
    let mut current_block_42: u64;
    ref_frame = LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME;
    while ref_frame as core::ffi::c_int <= ALTREF_FRAME as core::ffi::c_int {
        if (*cpi).ref_frame_flags
            & av1_ref_frame_flag_list[ref_frame as usize] as core::ffi::c_int != 0
        {
            let pool: *mut BufferPool = (*cm).buffer_pool;
            let ref_0: *const YV12_BUFFER_CONFIG = get_ref_frame_yv12_buf(cm, ref_frame)
                as *const YV12_BUFFER_CONFIG;
            if ref_0.is_null() {
                (*cpi)
                    .scaled_ref_buf[(ref_frame as core::ffi::c_int
                    - 1 as core::ffi::c_int) as usize] = 0 as *mut RefCntBuffer;
            } else {
                if (*(*cpi).ppi).use_svc != 0
                    && (*cpi).svc.force_zero_mode_spatial_ref != 0
                    && (*(*cpi).ppi).rtc_ref.set_ref_frame_config != 0
                {
                    if ref_frame as core::ffi::c_int == LAST_FRAME as core::ffi::c_int
                        && (*cpi).svc.skip_mvsearch_last != 0
                    {
                        current_block_42 = 0;
                    } else if ref_frame as core::ffi::c_int
                        == GOLDEN_FRAME as core::ffi::c_int
                        && (*cpi).svc.skip_mvsearch_gf != 0
                    {
                        current_block_42 = 0;
                    } else if ref_frame as core::ffi::c_int
                        == ALTREF_FRAME as core::ffi::c_int
                        && (*cpi).svc.skip_mvsearch_altref != 0
                    {
                        current_block_42 = 0;
                    } else {
                        current_block_42 = 1;
                    }
                } else {
                    current_block_42 = 1;
                }
                match current_block_42 {
                    0 => {}
                    _ => {
                        if !(is_one_pass_rt_params(cpi) != 0
                            && (*cpi).oxcf.superres_cfg.enable_superres
                                as core::ffi::c_int != 0
                            && ref_frame as core::ffi::c_int
                                == GOLDEN_FRAME as core::ffi::c_int
                            && (*cpi).rc.frame_num_last_gf_refresh
                                < (*cm).current_frame.frame_number as core::ffi::c_int
                                    - 1 as core::ffi::c_int)
                        {
                            if (*ref_0).c2rust_unnamed_1.c2rust_unnamed.y_crop_width
                                != (*cm).width
                                || (*ref_0).c2rust_unnamed_2.c2rust_unnamed.y_crop_height
                                    != (*cm).height
                            {
                                if ((*ref_0).c2rust_unnamed_1.c2rust_unnamed.y_crop_width
                                    > (*cm).width
                                    || (*ref_0).c2rust_unnamed_2.c2rust_unnamed.y_crop_height
                                        > (*cm).height) && (*ref_0).border < AOM_BORDER_IN_PIXELS
                                {
                                    let mut ref_fb: *mut RefCntBuffer = get_ref_frame_buf(
                                        cm,
                                        ref_frame,
                                    );
                                    if aom_yv12_realloc_with_new_border_c(
                                        &raw mut (*ref_fb).buf,
                                        AOM_BORDER_IN_PIXELS,
                                        (*cm).features.byte_alignment,
                                        (*cpi).alloc_pyramid,
                                        num_planes,
                                    ) != 0 as core::ffi::c_int
                                    {
                                        aom_internal_error(
                                            (*cm).error,
                                            AOM_CODEC_MEM_ERROR,
                                            b"Failed to allocate frame buffer\0" as *const u8
                                                as *const core::ffi::c_char,
                                        );
                                    }
                                }
                                let mut force_scaling: core::ffi::c_int = 0
                                    as core::ffi::c_int;
                                let mut new_fb: *mut RefCntBuffer = (*cpi)
                                    .scaled_ref_buf[(ref_frame as core::ffi::c_int
                                    - 1 as core::ffi::c_int) as usize];
                                if new_fb.is_null() {
                                    let new_fb_idx: core::ffi::c_int = get_free_fb(cm)
                                        as core::ffi::c_int;
                                    if new_fb_idx == INVALID_IDX {
                                        aom_internal_error(
                                            (*cm).error,
                                            AOM_CODEC_MEM_ERROR,
                                            b"Unable to find free frame buffer\0" as *const u8
                                                as *const core::ffi::c_char,
                                        );
                                    }
                                    force_scaling = 1 as core::ffi::c_int;
                                    new_fb = &raw mut *((*pool).frame_bufs)
                                        .offset(new_fb_idx as isize) as *mut RefCntBuffer;
                                }
                                if force_scaling != 0
                                    || (*new_fb)
                                        .buf
                                        .c2rust_unnamed_1
                                        .c2rust_unnamed
                                        .y_crop_width != (*cm).width
                                    || (*new_fb)
                                        .buf
                                        .c2rust_unnamed_2
                                        .c2rust_unnamed
                                        .y_crop_height != (*cm).height
                                {
                                    if aom_realloc_frame_buffer(
                                        &raw mut (*new_fb).buf,
                                        (*cm).width,
                                        (*cm).height,
                                        (*(*cm).seq_params).subsampling_x,
                                        (*(*cm).seq_params).subsampling_y,
                                        (*(*cm).seq_params).use_highbitdepth as core::ffi::c_int,
                                        AOM_BORDER_IN_PIXELS,
                                        (*cm).features.byte_alignment,
                                        0 as *mut aom_codec_frame_buffer_t,
                                        None,
                                        NULL,
                                        false_0 != 0,
                                        0 as core::ffi::c_int,
                                    ) != 0
                                    {
                                        if force_scaling != 0 {
                                            (*new_fb).ref_count -= 1;
                                        }
                                        aom_internal_error(
                                            (*cm).error,
                                            AOM_CODEC_MEM_ERROR,
                                            b"Failed to allocate frame buffer\0" as *const u8
                                                as *const core::ffi::c_char,
                                        );
                                    }
                                    let mut has_optimized_scaler: bool = av1_has_optimized_scaler(
                                        (*ref_0).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
                                        (*ref_0).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
                                        (*new_fb).buf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
                                        (*new_fb).buf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
                                    );
                                    if num_planes > 1 as core::ffi::c_int {
                                        has_optimized_scaler = has_optimized_scaler
                                            as core::ffi::c_int != 0
                                            && av1_has_optimized_scaler(
                                                (*ref_0).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width,
                                                (*ref_0).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height,
                                                (*new_fb).buf.c2rust_unnamed_1.c2rust_unnamed.uv_crop_width,
                                                (*new_fb).buf.c2rust_unnamed_2.c2rust_unnamed.uv_crop_height,
                                            ) as core::ffi::c_int != 0;
                                    }
                                    if use_optimized_scaler != 0
                                        && has_optimized_scaler as core::ffi::c_int != 0
                                        && (*(*cm).seq_params).bit_depth as core::ffi::c_uint
                                            == AOM_BITS_8 as core::ffi::c_int as core::ffi::c_uint
                                    {
                                        av1_resize_and_extend_frame_c(
                                            ref_0,
                                            &raw mut (*new_fb).buf,
                                            filter,
                                            phase,
                                            num_planes,
                                        );
                                    } else if !av1_resize_and_extend_frame_nonnormative(
                                        ref_0,
                                        &raw mut (*new_fb).buf,
                                        (*(*cm).seq_params).bit_depth as core::ffi::c_int,
                                        num_planes,
                                    ) {
                                        aom_internal_error(
                                            (*cm).error,
                                            AOM_CODEC_MEM_ERROR,
                                            b"Failed to allocate buffer during resize\0" as *const u8
                                                as *const core::ffi::c_char,
                                        );
                                    }
                                    (*cpi)
                                        .scaled_ref_buf[(ref_frame as core::ffi::c_int
                                        - 1 as core::ffi::c_int) as usize] = new_fb;
                                    alloc_frame_mvs(cm, new_fb);
                                }
                            } else {
                                let mut buf: *mut RefCntBuffer = get_ref_frame_buf(
                                    cm,
                                    ref_frame,
                                );
                                (*buf).buf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width = (*ref_0)
                                    .c2rust_unnamed_1
                                    .c2rust_unnamed
                                    .y_crop_width;
                                (*buf).buf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height = (*ref_0)
                                    .c2rust_unnamed_2
                                    .c2rust_unnamed
                                    .y_crop_height;
                                (*cpi)
                                    .scaled_ref_buf[(ref_frame as core::ffi::c_int
                                    - 1 as core::ffi::c_int) as usize] = buf;
                                (*buf).ref_count += 1;
                            }
                        }
                    }
                }
            }
        } else if has_no_stats_stage(cpi) == 0 {
            (*cpi)
                .scaled_ref_buf[(ref_frame as core::ffi::c_int - 1 as core::ffi::c_int)
                as usize] = 0 as *mut RefCntBuffer;
        }
        ref_frame += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_select_sb_size")]
pub unsafe extern "C-unwind" fn av1_select_sb_size(
    oxcf: *const AV1EncoderConfig,
    mut width: core::ffi::c_int,
    mut height: core::ffi::c_int,
    mut number_spatial_layers: core::ffi::c_int,
) -> BLOCK_SIZE {
    if (*oxcf).tool_cfg.superblock_size as core::ffi::c_uint
        == AOM_SUPERBLOCK_SIZE_64X64 as core::ffi::c_int as core::ffi::c_uint
    {
        return BLOCK_64X64;
    }
    if (*oxcf).tool_cfg.superblock_size as core::ffi::c_uint
        == AOM_SUPERBLOCK_SIZE_128X128 as core::ffi::c_int as core::ffi::c_uint
    {
        return BLOCK_128X128;
    }
    if (*oxcf).mode as core::ffi::c_int == ALLINTRA as core::ffi::c_int
        && ((*oxcf).q_cfg.deltaq_mode as core::ffi::c_int
            == DELTA_Q_PERCEPTUAL_AI as core::ffi::c_int
            || (*oxcf).q_cfg.deltaq_mode as core::ffi::c_int
                == DELTA_Q_USER_RATING_BASED as core::ffi::c_int)
    {
        return BLOCK_64X64;
    }
    if (*oxcf).q_cfg.deltaq_mode as core::ffi::c_int
        == DELTA_Q_VARIANCE_BOOST as core::ffi::c_int
    {
        return BLOCK_64X64;
    }
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !((*oxcf).tool_cfg.superblock_size as core::ffi::c_uint
            == AOM_SUPERBLOCK_SIZE_DYNAMIC as core::ffi::c_int as core::ffi::c_uint)
    {
        crate::platform::ferrisma_assert_fail(
            b"oxcf->tool_cfg.superblock_size == AOM_SUPERBLOCK_SIZE_DYNAMIC\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_utils.c\0" as *const u8
                as *const core::ffi::c_char,
            982 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 19],
                [core::ffi::c_char; 19],
            >(*b"av1_select_sb_size\0"))
                .as_ptr(),
        );
    } else {};
    if number_spatial_layers > 1 as core::ffi::c_int {
        return BLOCK_64X64
    } else if (*oxcf).resize_cfg.resize_mode as core::ffi::c_int
        != RESIZE_NONE as core::ffi::c_int
    {
        return (if (if (*oxcf).frm_dim_cfg.width < (*oxcf).frm_dim_cfg.height {
            (*oxcf).frm_dim_cfg.width
        } else {
            (*oxcf).frm_dim_cfg.height
        }) > 720 as core::ffi::c_int
        {
            BLOCK_128X128 as core::ffi::c_int
        } else {
            BLOCK_64X64 as core::ffi::c_int
        }) as BLOCK_SIZE
    } else if (*oxcf).mode as core::ffi::c_int == REALTIME as core::ffi::c_int {
        if (*oxcf).tune_cfg.content as core::ffi::c_uint
            == AOM_CONTENT_SCREEN as core::ffi::c_int as core::ffi::c_uint
        {
            let tile_cfg: *const TileConfig = &(*oxcf).tile_cfg;
            let num_tiles: core::ffi::c_int = ((1 as core::ffi::c_int)
                << (*tile_cfg).tile_columns)
                * ((1 as core::ffi::c_int) << (*tile_cfg).tile_rows);
            if (*oxcf).row_mt as core::ffi::c_int == 1 as core::ffi::c_int
                && (*oxcf).max_threads >= 4 as core::ffi::c_int
                && (*oxcf).max_threads >= num_tiles
                && (if width < height { width } else { height })
                    >= 720 as core::ffi::c_int
                && width * height
                    / (128 as core::ffi::c_int * 128 as core::ffi::c_int * num_tiles)
                    < 40 as core::ffi::c_int
            {
                return BLOCK_64X64
            } else {
                return (if (if width < height { width } else { height })
                    >= 720 as core::ffi::c_int
                {
                    BLOCK_128X128 as core::ffi::c_int
                } else {
                    BLOCK_64X64 as core::ffi::c_int
                }) as BLOCK_SIZE
            }
        } else {
            return (if (if width < height { width } else { height })
                > 720 as core::ffi::c_int
            {
                BLOCK_128X128 as core::ffi::c_int
            } else {
                BLOCK_64X64 as core::ffi::c_int
            }) as BLOCK_SIZE
        }
    }
    if (*oxcf).superres_cfg.superres_mode as core::ffi::c_uint
        == AOM_SUPERRES_NONE as core::ffi::c_int as core::ffi::c_uint
        && (*oxcf).resize_cfg.resize_mode as core::ffi::c_int
            == RESIZE_NONE as core::ffi::c_int
    {
        let mut is_480p_or_lesser: core::ffi::c_int = ((if width < height {
            width
        } else {
            height
        }) <= 480 as core::ffi::c_int) as core::ffi::c_int;
        if (*oxcf).speed >= 1 as core::ffi::c_int && is_480p_or_lesser != 0 {
            return BLOCK_64X64;
        }
        let mut is_1080p_or_lesser: core::ffi::c_int = ((if width < height {
            width
        } else {
            height
        }) <= 1080 as core::ffi::c_int) as core::ffi::c_int;
        if is_480p_or_lesser == 0 && is_1080p_or_lesser != 0
            && (*oxcf).mode as core::ffi::c_int == GOOD as core::ffi::c_int
            && (*oxcf).row_mt as core::ffi::c_int == 1 as core::ffi::c_int
            && (*oxcf).max_threads > 1 as core::ffi::c_int
            && (*oxcf).speed >= 5 as core::ffi::c_int
        {
            return BLOCK_64X64;
        }
        let is_4k_or_larger: core::ffi::c_int = ((if width < height {
            width
        } else {
            height
        }) >= 2160 as core::ffi::c_int) as core::ffi::c_int;
        if (*oxcf).mode as core::ffi::c_int == ALLINTRA as core::ffi::c_int
            && (*oxcf).speed >= 9 as core::ffi::c_int && is_4k_or_larger == 0
        {
            return BLOCK_64X64;
        }
    }
    return BLOCK_128X128;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_setup_frame")]
pub unsafe extern "C-unwind" fn av1_setup_frame(mut cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    if frame_is_intra_only(cm) != 0
        || (*cm).features.error_resilient_mode as core::ffi::c_int != 0
        || (*cpi).ext_flags.use_primary_ref_none as core::ffi::c_int != 0
    {
        av1_setup_past_independence(cm as *mut AV1Common);
    }
    if (*cm).current_frame.frame_type as core::ffi::c_int
        == KEY_FRAME as core::ffi::c_int && (*cm).show_frame != 0
        || frame_is_sframe(cm) != 0
    {
        if (*(*cpi).ppi).seq_params_locked == 0 {
            set_sb_size(
                (*cm).seq_params,
                av1_select_sb_size(
                    &raw mut (*cpi).oxcf,
                    (*cm).width,
                    (*cm).height,
                    (*(*cpi).ppi).number_spatial_layers as core::ffi::c_int,
                ),
            );
        }
    } else {
        let primary_ref_buf: *const RefCntBuffer = get_primary_ref_frame_buf(cm);
        if primary_ref_buf.is_null() {
            av1_setup_past_independence(cm as *mut AV1Common);
            (*cm).seg.update_map = 1 as uint8_t;
            (*cm).seg.update_data = 1 as uint8_t;
        } else {
            *(*cm).fc = (*primary_ref_buf).frame_context;
        }
    }
    memset(
        &raw mut (*(*cm).cur_frame).interp_filter_selected as *mut [core::ffi::c_int; 4]
            as *mut core::ffi::c_void,
        0 as core::ffi::c_int,
        ::core::mem::size_of::<[core::ffi::c_int; 4]>() as size_t,
    );
    (*cm).prev_frame = get_primary_ref_frame_buf(cm);
    (*cpi).vaq_refresh = 0 as core::ffi::c_int;
}
unsafe extern "C-unwind" fn get_interp_filter_selected(
    cm: *const AV1_COMMON,
    mut ref_0: MV_REFERENCE_FRAME,
    mut ifilter: InterpFilter,
) -> core::ffi::c_int {
    let buf: *const RefCntBuffer = get_ref_frame_buf(cm, ref_0);
    if buf.is_null() {
        return 0 as core::ffi::c_int;
    }
    return (*buf).interp_filter_selected[ifilter as usize];
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_setup_interp_filter_search_mask")]
pub unsafe extern "C-unwind" fn av1_setup_interp_filter_search_mask(
    mut cpi: *mut AV1_COMP,
) -> uint16_t {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let mut ref_total: [core::ffi::c_int; 8] = [0 as core::ffi::c_int; 8];
    let mut mask: uint16_t = ALLOW_ALL_INTERP_FILT_MASK as uint16_t;
    if (*cpi).last_frame_type as core::ffi::c_int == KEY_FRAME as core::ffi::c_int
        || (*cpi).refresh_frame.alt_ref_frame as core::ffi::c_int != 0
    {
        return mask;
    }
    let mut ref_0: MV_REFERENCE_FRAME = LAST_FRAME as core::ffi::c_int
        as MV_REFERENCE_FRAME;
    while ref_0 as core::ffi::c_int <= ALTREF_FRAME as core::ffi::c_int {
        let mut ifilter: InterpFilter = EIGHTTAP_REGULAR;
        while ifilter as core::ffi::c_int <= MULTITAP_SHARP as core::ffi::c_int {
            ref_total[ref_0 as usize] += get_interp_filter_selected(cm, ref_0, ifilter);
            ifilter += 1;
        }
        ref_0 += 1;
    }
    let mut ref_total_total: core::ffi::c_int = ref_total[LAST2_FRAME as core::ffi::c_int
        as usize] + ref_total[LAST3_FRAME as core::ffi::c_int as usize]
        + ref_total[GOLDEN_FRAME as core::ffi::c_int as usize]
        + ref_total[BWDREF_FRAME as core::ffi::c_int as usize]
        + ref_total[ALTREF2_FRAME as core::ffi::c_int as usize]
        + ref_total[ALTREF_FRAME as core::ffi::c_int as usize];
    let mut ifilter_0: InterpFilter = EIGHTTAP_REGULAR;
    while ifilter_0 as core::ffi::c_int <= MULTITAP_SHARP as core::ffi::c_int {
        let mut last_score: core::ffi::c_int = get_interp_filter_selected(
            cm,
            LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ifilter_0,
        ) * 30 as core::ffi::c_int;
        if ref_total[LAST_FRAME as core::ffi::c_int as usize] != 0
            && last_score <= ref_total[LAST_FRAME as core::ffi::c_int as usize]
        {
            let mut filter_score: core::ffi::c_int = get_interp_filter_selected(
                cm,
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ifilter_0,
            ) * 20 as core::ffi::c_int
                + get_interp_filter_selected(
                    cm,
                    LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                    ifilter_0,
                ) * 20 as core::ffi::c_int
                + get_interp_filter_selected(
                    cm,
                    GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                    ifilter_0,
                ) * 20 as core::ffi::c_int
                + get_interp_filter_selected(
                    cm,
                    BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                    ifilter_0,
                ) * 10 as core::ffi::c_int
                + get_interp_filter_selected(
                    cm,
                    ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                    ifilter_0,
                ) * 10 as core::ffi::c_int
                + get_interp_filter_selected(
                    cm,
                    ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                    ifilter_0,
                ) * 10 as core::ffi::c_int;
            if filter_score < ref_total_total {
                let mut filt_type: DUAL_FILTER_TYPE = (ifilter_0 as core::ffi::c_int
                    + SWITCHABLE_FILTERS as core::ffi::c_int
                        * ifilter_0 as core::ffi::c_int) as DUAL_FILTER_TYPE;
                reset_interp_filter_allowed_mask(&raw mut mask, filt_type);
            }
        }
        ifilter_0 += 1;
    }
    return mask;
}
pub const STRICT_PSNR_DIFF_THRESH: core::ffi::c_double = 0.9f64;
unsafe extern "C-unwind" fn screen_content_tools_determination(
    mut cpi: *mut AV1_COMP,
    allow_screen_content_tools_orig_decision: core::ffi::c_int,
    allow_intrabc_orig_decision: core::ffi::c_int,
    use_screen_content_tools_orig_decision: core::ffi::c_int,
    is_screen_content_type_orig_decision: core::ffi::c_int,
    pass: core::ffi::c_int,
    mut psnr: *mut PSNR_STATS,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let features: *mut FeatureFlags = &raw mut (*cm).features;
    let bit_depth: uint32_t = (*cpi).td.mb.e_mbd.bd as uint32_t;
    aom_calc_highbd_psnr(
        (*cpi).source,
        &raw mut (*(*cpi).common.cur_frame).buf,
        &raw mut *psnr.offset(pass as isize),
        bit_depth as core::ffi::c_uint,
        bit_depth as core::ffi::c_uint,
    );
    if pass != 1 as core::ffi::c_int {
        return;
    }
    let psnr_diff: core::ffi::c_double = (*psnr.offset(1 as core::ffi::c_int as isize))
        .psnr[0 as core::ffi::c_int as usize]
        - (*psnr.offset(0 as core::ffi::c_int as isize))
            .psnr[0 as core::ffi::c_int as usize];
    let palette_ratio: core::ffi::c_double = (*cpi).palette_pixel_num
        as core::ffi::c_double / ((*cm).height * (*cm).width) as core::ffi::c_double;
    let psnr_diff_is_large: core::ffi::c_int = (psnr_diff > STRICT_PSNR_DIFF_THRESH)
        as core::ffi::c_int;
    let ratio_is_large: core::ffi::c_int = (palette_ratio >= 0.0001f64
        && psnr_diff / palette_ratio > 4 as core::ffi::c_int as core::ffi::c_double)
        as core::ffi::c_int;
    let ratio_is_large_2: core::ffi::c_int = (psnr_diff > 0.1f64
        && palette_ratio >= 0.05f64
        && psnr_diff / palette_ratio > 2 as core::ffi::c_int as core::ffi::c_double)
        as core::ffi::c_int;
    let is_sc_encoding_much_better: core::ffi::c_int = (psnr_diff_is_large != 0
        || ratio_is_large != 0 || ratio_is_large_2 != 0) as core::ffi::c_int;
    if is_sc_encoding_much_better != 0 {
        (*features).allow_screen_content_tools = 1 as core::ffi::c_int != 0;
        (*features).allow_intrabc = allow_intrabc_orig_decision != 0
            || (*cpi).intrabc_used != 0;
        (*cpi).use_screen_content_tools = 1 as core::ffi::c_int;
        (*cpi).is_screen_content_type = 1 as core::ffi::c_int;
    } else {
        (*features).allow_screen_content_tools = allow_screen_content_tools_orig_decision
            != 0;
        (*features).allow_intrabc = allow_intrabc_orig_decision != 0;
        (*cpi).use_screen_content_tools = use_screen_content_tools_orig_decision;
        (*cpi).is_screen_content_type = is_screen_content_type_orig_decision;
    };
}
unsafe extern "C-unwind" fn set_encoding_params_for_screen_content(
    mut cpi: *mut AV1_COMP,
    pass: core::ffi::c_int,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    if pass == 0 as core::ffi::c_int {
        (*cm).features.allow_screen_content_tools = 0 as core::ffi::c_int != 0;
        (*cm).features.allow_intrabc = 0 as core::ffi::c_int != 0;
        (*cpi).use_screen_content_tools = 0 as core::ffi::c_int;
        (*cpi).sf.part_sf.partition_search_type = FIXED_PARTITION as core::ffi::c_int
            as PARTITION_SEARCH_TYPE;
        (*cpi).sf.part_sf.fixed_partition_size = BLOCK_32X32;
        return;
    }
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(pass == 1 as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"pass == 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_utils.c\0" as *const u8
                as *const core::ffi::c_char,
            1197 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 39],
                [core::ffi::c_char; 39],
            >(*b"set_encoding_params_for_screen_content\0"))
                .as_ptr(),
        );
    } else {};
    (*cm).features.allow_screen_content_tools = 1 as core::ffi::c_int != 0;
    (*cpi).use_screen_content_tools = 1 as core::ffi::c_int;
    (*cpi).sf.part_sf.partition_search_type = FIXED_PARTITION as core::ffi::c_int
        as PARTITION_SEARCH_TYPE;
    (*cpi).sf.part_sf.fixed_partition_size = BLOCK_32X32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_determine_sc_tools_with_encoding")]
pub unsafe extern "C-unwind" fn av1_determine_sc_tools_with_encoding(
    mut cpi: *mut AV1_COMP,
    q_orig: core::ffi::c_int,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let oxcf: *const AV1EncoderConfig = &raw mut (*cpi).oxcf;
    let q_cfg: *const QuantizationCfg = &(*oxcf).q_cfg;
    let mut psnr: [PSNR_STATS; 2] = [PSNR_STATS {
        psnr: [0.; 4],
        sse: [0; 4],
        samples: [0; 4],
        psnr_hbd: [0.; 4],
        sse_hbd: [0; 4],
        samples_hbd: [0; 4],
    }; 2];
    let is_key_frame: core::ffi::c_int = ((*cm).current_frame.frame_type
        as core::ffi::c_int == KEY_FRAME as core::ffi::c_int) as core::ffi::c_int;
    let allow_screen_content_tools_orig_decision: core::ffi::c_int = (*cm)
        .features
        .allow_screen_content_tools as core::ffi::c_int;
    let allow_intrabc_orig_decision: core::ffi::c_int = (*cm).features.allow_intrabc
        as core::ffi::c_int;
    let use_screen_content_tools_orig_decision: core::ffi::c_int = (*cpi)
        .use_screen_content_tools;
    let is_screen_content_type_orig_decision: core::ffi::c_int = (*cpi)
        .is_screen_content_type;
    if (*cpi).sf.rt_sf.use_nonrd_pick_mode != 0
        || (*oxcf).kf_cfg.fwd_kf_enabled as core::ffi::c_int != 0
        || (*cpi).superres_mode as core::ffi::c_uint
            != AOM_SUPERRES_NONE as core::ffi::c_int as core::ffi::c_uint
        || (*oxcf).mode as core::ffi::c_int == REALTIME as core::ffi::c_int
        || use_screen_content_tools_orig_decision != 0 || is_key_frame == 0
    {
        return;
    }
    let q_for_screen_content_quick_run: core::ffi::c_int = if is_lossless_requested(
        &(*oxcf).rc_cfg,
    ) != 0
    {
        q_orig
    } else if q_orig > 244 as core::ffi::c_int {
        q_orig
    } else {
        244 as core::ffi::c_int
    };
    let partition_search_type_orig: core::ffi::c_int = (*cpi)
        .sf
        .part_sf
        .partition_search_type as core::ffi::c_int;
    let fixed_partition_block_size_orig: BLOCK_SIZE = (*cpi)
        .sf
        .part_sf
        .fixed_partition_size;
    (*cpi).source = av1_realloc_and_scale_if_required(
        cm,
        (*cpi).unscaled_source,
        &raw mut (*cpi).scaled_source,
        (*cm).features.interp_filter,
        0 as core::ffi::c_int,
        false_0 != 0,
        false_0 != 0,
        (*cpi).oxcf.border_in_pixels,
        (*cpi).alloc_pyramid,
    );
    if !((*cpi).unscaled_last_source).is_null() {
        (*cpi).last_source = av1_realloc_and_scale_if_required(
            cm,
            (*cpi).unscaled_last_source,
            &raw mut (*cpi).scaled_last_source,
            (*cm).features.interp_filter,
            0 as core::ffi::c_int,
            false_0 != 0,
            false_0 != 0,
            (*cpi).oxcf.border_in_pixels,
            (*cpi).alloc_pyramid,
        );
    }
    av1_setup_frame(cpi);
    if (*cm).seg.enabled != 0 {
        if (*cm).seg.update_data == 0 && !((*cm).prev_frame).is_null() {
            segfeatures_copy(&raw mut (*cm).seg, &raw mut (*(*cm).prev_frame).seg);
            (*cm).seg.enabled = (*(*cm).prev_frame).seg.enabled;
        } else {
            av1_calculate_segdata(&raw mut (*cm).seg);
        }
    } else {
        memset(
            &raw mut (*cm).seg as *mut segmentation as *mut core::ffi::c_void,
            0 as core::ffi::c_int,
            ::core::mem::size_of::<segmentation>() as size_t,
        );
    }
    segfeatures_copy(&raw mut (*(*cm).cur_frame).seg, &raw mut (*cm).seg);
    (*(*cm).cur_frame).seg.enabled = (*cm).seg.enabled;
    let mut pass: core::ffi::c_int = 0 as core::ffi::c_int;
    while pass < 2 as core::ffi::c_int {
        set_encoding_params_for_screen_content(cpi, pass);
        av1_set_quantizer(
            cm as *mut AV1Common,
            (*q_cfg).qm_minlevel,
            (*q_cfg).qm_maxlevel,
            q_for_screen_content_quick_run,
            (*q_cfg).enable_chroma_deltaq as core::ffi::c_int,
            (*q_cfg).enable_hdr_deltaq as core::ffi::c_int,
            (*oxcf).mode as core::ffi::c_int == ALLINTRA as core::ffi::c_int,
            (*oxcf).tune_cfg.tuning,
        );
        av1_set_speed_features_qindex_dependent(cpi as *mut AV1_COMP, (*oxcf).speed);
        av1_init_quantizer(
            &raw mut (*cpi).enc_quant_dequant_params,
            &raw mut (*cm).quant_params,
            (*(*cm).seq_params).bit_depth,
            (*oxcf).algo_cfg.sharpness,
        );
        av1_set_variance_partition_thresholds(
            cpi,
            q_for_screen_content_quick_run,
            0 as core::ffi::c_int,
        );
        av1_encode_frame(cpi as *mut AV1_COMP);
        screen_content_tools_determination(
            cpi,
            allow_screen_content_tools_orig_decision,
            allow_intrabc_orig_decision,
            use_screen_content_tools_orig_decision,
            is_screen_content_type_orig_decision,
            pass,
            psnr.as_mut_ptr(),
        );
        pass += 1;
    }
    (*cpi).sf.part_sf.partition_search_type = partition_search_type_orig
        as PARTITION_SEARCH_TYPE;
    (*cpi).sf.part_sf.fixed_partition_size = fixed_partition_block_size_orig;
    if !(*cm).features.allow_screen_content_tools {
        free_token_info(&raw mut (*cpi).token_info);
    }
}
unsafe extern "C-unwind" fn fix_interp_filter(
    interp_filter: *mut InterpFilter,
    counts: *const FRAME_COUNTS,
) {
    if *interp_filter as core::ffi::c_int == SWITCHABLE as core::ffi::c_int {
        let mut count: [core::ffi::c_int; 3] = [0 as core::ffi::c_int; 3];
        let mut num_filters_used: core::ffi::c_int = 0 as core::ffi::c_int;
        let mut i: core::ffi::c_int = 0 as core::ffi::c_int;
        while i < SWITCHABLE_FILTERS as core::ffi::c_int {
            let mut j: core::ffi::c_int = 0 as core::ffi::c_int;
            while j
                < (SWITCHABLE_FILTERS as core::ffi::c_int + 1 as core::ffi::c_int)
                    * 4 as core::ffi::c_int
            {
                count[i as usize] = (count[i as usize] as core::ffi::c_uint)
                    .wrapping_add((*counts).switchable_interp[j as usize][i as usize])
                    as core::ffi::c_int as core::ffi::c_int;
                j += 1;
            }
            num_filters_used
                += (count[i as usize] > 0 as core::ffi::c_int) as core::ffi::c_int;
            i += 1;
        }
        if num_filters_used == 1 as core::ffi::c_int {
            let mut i_0: core::ffi::c_int = 0 as core::ffi::c_int;
            while i_0 < SWITCHABLE_FILTERS as core::ffi::c_int {
                if count[i_0 as usize] != 0 {
                    *interp_filter = i_0 as InterpFilter;
                    break;
                } else {
                    i_0 += 1;
                }
            }
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_finalize_encoded_frame")]
pub unsafe extern "C-unwind" fn av1_finalize_encoded_frame(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let current_frame: *mut CurrentFrame = &raw mut (*cm).current_frame;
    if (*(*cm).seq_params).reduced_still_picture_hdr == 0
        && encode_show_existing_frame(cm) != 0
    {
        if cfg!(debug_assertions) as core::ffi::c_int != 0
            && !((*cpi).existing_fb_idx_to_show >= 0 as core::ffi::c_int
                && (*cpi).existing_fb_idx_to_show < REF_FRAMES as core::ffi::c_int)
        {
            crate::platform::ferrisma_assert_fail(
                b"cpi->existing_fb_idx_to_show >= 0 && cpi->existing_fb_idx_to_show < REF_FRAMES\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_utils.c\0" as *const u8
                    as *const core::ffi::c_char,
                1332 as core::ffi::c_uint,
                (::core::mem::transmute::<
                    [u8; 27],
                    [core::ffi::c_char; 27],
                >(*b"av1_finalize_encoded_frame\0"))
                    .as_ptr(),
            );
        } else {};
        let frame_to_show: *mut RefCntBuffer = (*cm)
            .ref_frame_map[(*cpi).existing_fb_idx_to_show as usize];
        if frame_to_show.is_null() {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_UNSUP_BITSTREAM,
                b"Buffer does not contain a reconstructed frame\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
        if cfg!(debug_assertions) as core::ffi::c_int != 0
            && !((*frame_to_show).ref_count > 0 as core::ffi::c_int)
        {
            crate::platform::ferrisma_assert_fail(
                b"frame_to_show->ref_count > 0\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_utils.c\0" as *const u8
                    as *const core::ffi::c_char,
                1340 as core::ffi::c_uint,
                (::core::mem::transmute::<
                    [u8; 27],
                    [core::ffi::c_char; 27],
                >(*b"av1_finalize_encoded_frame\0"))
                    .as_ptr(),
            );
        } else {};
        assign_frame_buffer_p(&raw mut (*cm).cur_frame, frame_to_show);
    }
    if encode_show_existing_frame(cm) == 0
        && (*(*cm).seq_params).film_grain_params_present as core::ffi::c_int != 0
        && ((*cm).show_frame != 0 || (*cm).showable_frame != 0)
    {
        (*(*cm).cur_frame).film_grain_params = (*cm).film_grain_params;
        if (*current_frame).frame_type as core::ffi::c_int
            != INTER_FRAME as core::ffi::c_int
        {
            (*(*cm).cur_frame).film_grain_params.update_parameters = 1
                as core::ffi::c_int;
        }
        (*cm).film_grain_params.random_seed = ((*cm).film_grain_params.random_seed
            as core::ffi::c_int + 3381 as core::ffi::c_int) as uint16_t;
        if (*cm).film_grain_params.random_seed as core::ffi::c_int
            == 0 as core::ffi::c_int
        {
            (*cm).film_grain_params.random_seed = 7391 as uint16_t;
        }
    }
    let mut tile_col: core::ffi::c_int = 0 as core::ffi::c_int;
    while tile_col < (*cm).tiles.cols {
        let mut tile_row: core::ffi::c_int = 0 as core::ffi::c_int;
        while tile_row < (*cm).tiles.rows {
            let tile_idx: core::ffi::c_int = tile_row * (*cm).tiles.cols + tile_col;
            (*((*cpi).tile_data).offset(tile_idx as isize)).tctx = *(*cm).fc;
            tile_row += 1;
        }
        tile_col += 1;
    }
    if frame_is_intra_only(cm) == 0 {
        fix_interp_filter(&raw mut (*cm).features.interp_filter, (*cpi).td.counts);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_is_integer_mv")]
pub unsafe extern "C-unwind" fn av1_is_integer_mv(
    mut cur_picture: *const YV12_BUFFER_CONFIG,
    mut last_picture: *const YV12_BUFFER_CONFIG,
    force_intpel_info: *mut ForceIntegerMVInfo,
) -> core::ffi::c_int {
    let mut k: core::ffi::c_int = 0;
    let block_size: core::ffi::c_int = FORCE_INT_MV_DECISION_BLOCK_SIZE;
    let threshold_current: core::ffi::c_double = 0.8f64;
    let threshold_average: core::ffi::c_double = 0.95f64;
    let max_history_size: core::ffi::c_int = 32 as core::ffi::c_int;
    let mut T: core::ffi::c_int = 0 as core::ffi::c_int;
    let mut C: core::ffi::c_int = 0 as core::ffi::c_int;
    let mut S: core::ffi::c_int = 0 as core::ffi::c_int;
    let pic_width: core::ffi::c_int = (*cur_picture)
        .c2rust_unnamed
        .c2rust_unnamed
        .y_width;
    let pic_height: core::ffi::c_int = (*cur_picture)
        .c2rust_unnamed_0
        .c2rust_unnamed
        .y_height;
    let mut i: core::ffi::c_int = 0 as core::ffi::c_int;
    while i + block_size <= pic_height {
        let mut j: core::ffi::c_int = 0 as core::ffi::c_int;
        while j + block_size <= pic_width {
            let x_pos: core::ffi::c_int = j;
            let y_pos: core::ffi::c_int = i;
            let mut match_0: core::ffi::c_int = 1 as core::ffi::c_int;
            T += 1;
            let mut p_cur: *mut uint8_t = (*cur_picture)
                .c2rust_unnamed_4
                .c2rust_unnamed
                .y_buffer;
            let mut p_ref: *mut uint8_t = (*last_picture)
                .c2rust_unnamed_4
                .c2rust_unnamed
                .y_buffer;
            let mut stride_cur: core::ffi::c_int = (*cur_picture)
                .c2rust_unnamed_3
                .c2rust_unnamed
                .y_stride;
            let mut stride_ref: core::ffi::c_int = (*last_picture)
                .c2rust_unnamed_3
                .c2rust_unnamed
                .y_stride;
            p_cur = p_cur.offset((y_pos * stride_cur + x_pos) as isize);
            p_ref = p_ref.offset((y_pos * stride_ref + x_pos) as isize);
            if (*cur_picture).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
                let mut p16_cur: *mut uint16_t = ((p_cur as uintptr_t)
                    << 1 as core::ffi::c_int) as *mut uint16_t;
                let mut p16_ref: *mut uint16_t = ((p_ref as uintptr_t)
                    << 1 as core::ffi::c_int) as *mut uint16_t;
                let mut tmpY: core::ffi::c_int = 0 as core::ffi::c_int;
                while tmpY < block_size && match_0 != 0 {
                    let mut tmpX: core::ffi::c_int = 0 as core::ffi::c_int;
                    while tmpX < block_size && match_0 != 0 {
                        if *p16_cur.offset(tmpX as isize) as core::ffi::c_int
                            != *p16_ref.offset(tmpX as isize) as core::ffi::c_int
                        {
                            match_0 = 0 as core::ffi::c_int;
                        }
                        tmpX += 1;
                    }
                    p16_cur = p16_cur.offset(stride_cur as isize);
                    p16_ref = p16_ref.offset(stride_ref as isize);
                    tmpY += 1;
                }
            } else {
                let mut tmpY_0: core::ffi::c_int = 0 as core::ffi::c_int;
                while tmpY_0 < block_size && match_0 != 0 {
                    let mut tmpX_0: core::ffi::c_int = 0 as core::ffi::c_int;
                    while tmpX_0 < block_size && match_0 != 0 {
                        if *p_cur.offset(tmpX_0 as isize) as core::ffi::c_int
                            != *p_ref.offset(tmpX_0 as isize) as core::ffi::c_int
                        {
                            match_0 = 0 as core::ffi::c_int;
                        }
                        tmpX_0 += 1;
                    }
                    p_cur = p_cur.offset(stride_cur as isize);
                    p_ref = p_ref.offset(stride_ref as isize);
                    tmpY_0 += 1;
                }
            }
            if match_0 != 0 {
                C += 1;
            } else if av1_hash_is_horizontal_perfect(
                cur_picture,
                block_size,
                x_pos,
                y_pos,
            ) != 0
                || av1_hash_is_vertical_perfect(cur_picture, block_size, x_pos, y_pos)
                    != 0
            {
                S += 1;
            }
            j += block_size;
        }
        i += block_size;
    }
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(T > 0 as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"T > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_utils.c\0" as *const u8
                as *const core::ffi::c_char,
            1442 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 18],
                [core::ffi::c_char; 18],
            >(*b"av1_is_integer_mv\0"))
                .as_ptr(),
        );
    } else {};
    let mut cs_rate: core::ffi::c_double = (C + S) as core::ffi::c_double
        / T as core::ffi::c_double;
    (*force_intpel_info).cs_rate_array[(*force_intpel_info).rate_index as usize] = cs_rate;
    (*force_intpel_info).rate_index = ((*force_intpel_info).rate_index
        + 1 as core::ffi::c_int) % max_history_size;
    (*force_intpel_info).rate_size += 1;
    (*force_intpel_info).rate_size = if (*force_intpel_info).rate_size < max_history_size
    {
        (*force_intpel_info).rate_size
    } else {
        max_history_size
    };
    if cs_rate < threshold_current {
        return 0 as core::ffi::c_int;
    }
    if C == T {
        return 1 as core::ffi::c_int;
    }
    let mut cs_average: core::ffi::c_double = 0.0f64;
    k = 0 as core::ffi::c_int;
    while k < (*force_intpel_info).rate_size {
        cs_average += (*force_intpel_info).cs_rate_array[k as usize];
        k += 1;
    }
    cs_average /= (*force_intpel_info).rate_size as core::ffi::c_double;
    if cs_average < threshold_average {
        return 0 as core::ffi::c_int;
    }
    if T - C - S < 0 as core::ffi::c_int {
        return 1 as core::ffi::c_int;
    }
    if cs_average > 1.01f64 {
        return 1 as core::ffi::c_int;
    }
    return 0 as core::ffi::c_int;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_set_mb_ssim_rdmult_scaling")]
pub unsafe extern "C-unwind" fn av1_set_mb_ssim_rdmult_scaling(mut cpi: *mut AV1_COMP) {
    let mi_params: *const CommonModeInfoParams = &raw mut (*cpi).common.mi_params;
    let xd: *const MACROBLOCKD = &raw mut (*cpi).td.mb.e_mbd;
    let mut y_buffer: *mut uint8_t = (*(*cpi).source)
        .c2rust_unnamed_4
        .c2rust_unnamed
        .y_buffer;
    let y_stride: core::ffi::c_int = (*(*cpi).source)
        .c2rust_unnamed_3
        .c2rust_unnamed
        .y_stride;
    let block_size: core::ffi::c_int = BLOCK_16X16 as core::ffi::c_int
        as core::ffi::c_int;
    let num_mi_w: core::ffi::c_int = mi_size_wide[block_size as usize]
        as core::ffi::c_int;
    let num_mi_h: core::ffi::c_int = mi_size_high[block_size as usize]
        as core::ffi::c_int;
    let num_cols: core::ffi::c_int = ((*mi_params).mi_cols + num_mi_w
        - 1 as core::ffi::c_int) / num_mi_w;
    let num_rows: core::ffi::c_int = ((*mi_params).mi_rows + num_mi_h
        - 1 as core::ffi::c_int) / num_mi_h;
    let mut log_sum: core::ffi::c_double = 0.0f64;
    let mut row: core::ffi::c_int = 0 as core::ffi::c_int;
    while row < num_rows {
        let mut col: core::ffi::c_int = 0 as core::ffi::c_int;
        while col < num_cols {
            let mut var: core::ffi::c_double = 0.0f64;
            let mut num_of_var: core::ffi::c_double = 0.0f64;
            let index: core::ffi::c_int = row * num_cols + col;
            let mut mi_row: core::ffi::c_int = row * num_mi_h;
            while mi_row < (*mi_params).mi_rows
                && mi_row < (row + 1 as core::ffi::c_int) * num_mi_h
            {
                let mut mi_col: core::ffi::c_int = col * num_mi_w;
                while mi_col < (*mi_params).mi_cols
                    && mi_col < (col + 1 as core::ffi::c_int) * num_mi_w
                {
                    let mut buf: buf_2d = buf_2d {
                        buf: 0 as *mut uint8_t,
                        buf0: 0 as *mut uint8_t,
                        width: 0,
                        height: 0,
                        stride: 0,
                    };
                    let row_offset_y: core::ffi::c_int = mi_row << 2 as core::ffi::c_int;
                    let col_offset_y: core::ffi::c_int = mi_col << 2 as core::ffi::c_int;
                    buf.buf = y_buffer
                        .offset((row_offset_y * y_stride) as isize)
                        .offset(col_offset_y as isize);
                    buf.stride = y_stride;
                    var
                        += av1_get_perpixel_variance_facade(
                            cpi,
                            xd,
                            &raw mut buf,
                            BLOCK_8X8,
                            AOM_PLANE_Y,
                        ) as core::ffi::c_double;
                    num_of_var += 1.0f64;
                    mi_col += 2 as core::ffi::c_int;
                }
                mi_row += 2 as core::ffi::c_int;
            }
            var = var / num_of_var;
            var = 67.035434f64
                * (1 as core::ffi::c_int as core::ffi::c_double
                    - exp(-0.0021489f64 * var)) + 17.492222f64;
            if cfg!(debug_assertions) as core::ffi::c_int != 0
                && !(var > 17.0f64 && var < 85.0f64)
            {
                crate::platform::ferrisma_assert_fail(
                    b"var > 17.0 && var < 85.0\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encoder_utils.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1532 as core::ffi::c_uint,
                    (::core::mem::transmute::<
                        [u8; 31],
                        [core::ffi::c_char; 31],
                    >(*b"av1_set_mb_ssim_rdmult_scaling\0"))
                        .as_ptr(),
                );
            } else {};
            *((*cpi).ssim_rdmult_scaling_factors).offset(index as isize) = var;
            log_sum += log(var);
            col += 1;
        }
        row += 1;
    }
    log_sum = exp(log_sum / (num_rows * num_cols) as core::ffi::c_double);
    let mut row_0: core::ffi::c_int = 0 as core::ffi::c_int;
    while row_0 < num_rows {
        let mut col_0: core::ffi::c_int = 0 as core::ffi::c_int;
        while col_0 < num_cols {
            let index_0: core::ffi::c_int = row_0 * num_cols + col_0;
            *((*cpi).ssim_rdmult_scaling_factors).offset(index_0 as isize) /= log_sum;
            col_0 += 1;
        }
        row_0 += 1;
    }
}
unsafe extern "C-unwind" fn save_extra_coding_context(mut cpi: *mut AV1_COMP) {
    let cc: *mut CODING_CONTEXT = &raw mut (*cpi).coding_context;
    let mut cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    (*cc).lf = (*cm).lf;
    (*cc).cdef_info = (*cm).cdef_info;
    (*cc).rc = (*cpi).rc;
    (*cc).mv_stats = (*(*cpi).ppi).mv_stats;
    (*cc).frame_number = (*cpi).common.current_frame.frame_number;
    (*cc).frame_index_set = (*cpi).frame_index_set;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_save_all_coding_context")]
pub unsafe extern "C-unwind" fn av1_save_all_coding_context(mut cpi: *mut AV1_COMP) {
    save_extra_coding_context(cpi);
    if frame_is_intra_only(&raw mut (*cpi).common) == 0 {
        release_scaled_references(cpi);
    }
}

extern "C" {
    fn memcpy(
        destination: *mut core::ffi::c_void,
        source: *const core::ffi::c_void,
        size: size_t,
    ) -> *mut core::ffi::c_void;
    fn memset(
        destination: *mut core::ffi::c_void,
        value: core::ffi::c_int,
        size: size_t,
    ) -> *mut core::ffi::c_void;
    fn abs(x: core::ffi::c_int) -> core::ffi::c_int;
    fn rint(x: core::ffi::c_double) -> core::ffi::c_double;
    fn sqrt(x: core::ffi::c_double) -> core::ffi::c_double;
    fn exp(x: core::ffi::c_double) -> core::ffi::c_double;
    fn log(x: core::ffi::c_double) -> core::ffi::c_double;
    fn pthread_mutex_lock(mutex: *mut pthread_mutex_t) -> core::ffi::c_int;
    fn pthread_mutex_unlock(mutex: *mut pthread_mutex_t) -> core::ffi::c_int;
}
