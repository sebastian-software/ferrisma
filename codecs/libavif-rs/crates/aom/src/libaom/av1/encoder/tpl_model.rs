/*
 * Copyright (c) 2019, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Mechanically translated from upstream/aom/av1/encoder/tpl_model.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.
extern "C-unwind" {
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_alloc_frame_buffer")]
    fn aom_alloc_frame_buffer(
        ybf: *mut YV12_BUFFER_CONFIG,
        width: core::ffi::c_int,
        height: core::ffi::c_int,
        ss_x: core::ffi::c_int,
        ss_y: core::ffi::c_int,
        use_highbitdepth: core::ffi::c_int,
        border: core::ffi::c_int,
        byte_alignment: core::ffi::c_int,
        alloc_pyramid: bool,
        alloc_y_plane_only: core::ffi::c_int,
    ) -> core::ffi::c_int;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_ss_size_lookup")]
    static av1_ss_size_lookup: [[[BLOCK_SIZE; 2]; 2]; 22];
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_memalign")]
    fn aom_memalign(align: size_t, size: size_t) -> *mut core::ffi::c_void;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_calloc")]
    fn aom_calloc(num: size_t, size: size_t) -> *mut core::ffi::c_void;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_free")]
    fn aom_free(memblk: *mut core::ffi::c_void);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_dc_quant_QTX")]
    fn av1_dc_quant_QTX(
        qindex: core::ffi::c_int,
        delta: core::ffi::c_int,
        bit_depth: aom_bit_depth_t,
    ) -> int16_t;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_init_mv_probs")]
    fn av1_init_mv_probs(cm: *mut AV1Common);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_setup_scale_factors_for_frame")]
    fn av1_setup_scale_factors_for_frame(
        sf: *mut scale_factors,
        other_w: core::ffi::c_int,
        other_h: core::ffi::c_int,
        this_w: core::ffi::c_int,
        this_h: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_tile_init")]
    fn av1_tile_init(
        tile: *mut TileInfo,
        cm: *const AV1Common,
        row: core::ffi::c_int,
        col: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_highbd_subtract_block")]
    static mut aom_highbd_subtract_block: Option<
        unsafe extern "C-unwind" fn(
            core::ffi::c_int,
            core::ffi::c_int,
            *mut int16_t,
            ptrdiff_t,
            *const uint8_t,
            ptrdiff_t,
            *const uint8_t,
            ptrdiff_t,
        ) -> (),
    >;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_satd_c")]
    fn aom_satd_c(
        coeff: *const tran_low_t,
        length: core::ffi::c_int,
    ) -> core::ffi::c_int;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_subtract_block")]
    static mut aom_subtract_block: Option<
        unsafe extern "C-unwind" fn(
            core::ffi::c_int,
            core::ffi::c_int,
            *mut int16_t,
            ptrdiff_t,
            *const uint8_t,
            ptrdiff_t,
            *const uint8_t,
            ptrdiff_t,
        ) -> (),
    >;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_extend_frame_borders_c")]
    fn aom_extend_frame_borders_c(
        ybf: *mut yv12_buffer_config,
        num_planes: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_block_error")]
    static mut av1_block_error: Option<
        unsafe extern "C-unwind" fn(
            *const tran_low_t,
            *const tran_low_t,
            intptr_t,
            *mut int64_t,
        ) -> int64_t,
    >;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_block_error")]
    static mut av1_highbd_block_error: Option<
        unsafe extern "C-unwind" fn(
            *const tran_low_t,
            *const tran_low_t,
            intptr_t,
            *mut int64_t,
            core::ffi::c_int,
        ) -> int64_t,
    >;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_internal_error")]
    fn aom_internal_error(
        info: *mut aom_internal_error_info,
        error: aom_codec_err_t,
        fmt: *const core::ffi::c_char,
        ...
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_inverse_transform_block")]
    fn av1_inverse_transform_block(
        xd: *const MACROBLOCKD,
        dqcoeff: *const tran_low_t,
        plane: core::ffi::c_int,
        tx_type: TX_TYPE,
        tx_size: TX_SIZE,
        dst: *mut uint8_t,
        stride: core::ffi::c_int,
        eob: core::ffi::c_int,
        reduced_tx_set: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_predict_intra_block")]
    fn av1_predict_intra_block(
        xd: *const MACROBLOCKD,
        sb_size: BLOCK_SIZE,
        enable_intra_edge_filter: core::ffi::c_int,
        wpx: core::ffi::c_int,
        hpx: core::ffi::c_int,
        tx_size: TX_SIZE,
        mode: PREDICTION_MODE,
        angle_delta: core::ffi::c_int,
        use_palette: core::ffi::c_int,
        filter_intra_mode: FILTER_INTRA_MODE,
        ref_0: *const uint8_t,
        ref_stride: core::ffi::c_int,
        dst: *mut uint8_t,
        dst_stride: core::ffi::c_int,
        col_off: core::ffi::c_int,
        row_off: core::ffi::c_int,
        plane: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_lookahead_peek")]
    fn av1_lookahead_peek(
        ctx: *mut lookahead_ctx,
        index: core::ffi::c_int,
        stage: COMPRESSOR_STAGE,
    ) -> *mut lookahead_entry;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_convert_qindex_to_q")]
    fn av1_convert_qindex_to_q(
        qindex: core::ffi::c_int,
        bit_depth: aom_bit_depth_t,
    ) -> core::ffi::c_double;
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
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_extrc_send_tpl_stats")]
    fn av1_extrc_send_tpl_stats(
        ext_ratectrl: *mut AOM_EXT_RATECTRL,
        extrc_tpl_gop_stats: *const AomTplGopStats,
    ) -> aom_codec_err_t;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_scan_orders")]
    static av1_scan_orders: [[SCAN_ORDER; 16]; 19];
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_frame_init_quantizer")]
    fn av1_frame_init_quantizer(cpi: *mut AV1_COMP);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_quantize_fp_facade")]
    fn av1_quantize_fp_facade(
        coeff_ptr: *const tran_low_t,
        n_coeffs: intptr_t,
        p: *const MACROBLOCK_PLANE,
        qcoeff_ptr: *mut tran_low_t,
        dqcoeff_ptr: *mut tran_low_t,
        eob_ptr: *mut uint16_t,
        sc: *const SCAN_ORDER,
        qparam: *const QUANT_PARAM,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_highbd_quantize_fp_facade")]
    fn av1_highbd_quantize_fp_facade(
        coeff_ptr: *const tran_low_t,
        n_coeffs: intptr_t,
        p: *const MACROBLOCK_PLANE,
        qcoeff_ptr: *mut tran_low_t,
        dqcoeff_ptr: *mut tran_low_t,
        eob_ptr: *mut uint16_t,
        sc: *const SCAN_ORDER,
        qparam: *const QUANT_PARAM,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_compute_rd_mult_based_on_qindex")]
    fn av1_compute_rd_mult_based_on_qindex(
        bit_depth: aom_bit_depth_t,
        update_type: FRAME_UPDATE_TYPE,
        qindex: core::ffi::c_int,
        tuning: aom_tune_metric,
        mode: MODE,
    ) -> core::ffi::c_int;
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
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_set_sad_per_bit")]
    fn av1_set_sad_per_bit(
        cpi: *const AV1_COMP,
        sadperbit: *mut core::ffi::c_int,
        qindex: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_setup_pred_block")]
    fn av1_setup_pred_block(
        xd: *const MACROBLOCKD,
        dst: *mut buf_2d,
        src: *const YV12_BUFFER_CONFIG,
        scale: *const scale_factors,
        scale_uv: *const scale_factors,
        num_planes: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_fill_mv_costs")]
    fn av1_fill_mv_costs(
        nmvc: *const nmv_context,
        integer_mv: core::ffi::c_int,
        usehp: core::ffi::c_int,
        mv_costs: *mut MvCosts,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_make_default_fullpel_ms_params")]
    fn av1_make_default_fullpel_ms_params(
        ms_params: *mut FULLPEL_MOTION_SEARCH_PARAMS,
        cpi: *const AV1_COMP,
        x: *mut MACROBLOCK,
        bsize: BLOCK_SIZE,
        ref_mv: *const MV,
        start_mv: FULLPEL_MV,
        search_sites: *const search_site_config,
        search_method: SEARCH_METHODS,
        fine_search_interval: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_full_pixel_search")]
    fn av1_full_pixel_search(
        start_mv: FULLPEL_MV,
        ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
        step_param: core::ffi::c_int,
        cost_list: *mut core::ffi::c_int,
        best_mv: *mut FULLPEL_MV,
        best_mv_stats: *mut FULLPEL_MV_STATS,
        second_best_mv: *mut FULLPEL_MV,
    ) -> core::ffi::c_int;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_make_default_subpel_ms_params")]
    fn av1_make_default_subpel_ms_params(
        ms_params: *mut SUBPEL_MOTION_SEARCH_PARAMS,
        cpi: *const AV1_COMP,
        x: *const MACROBLOCK,
        bsize: BLOCK_SIZE,
        ref_mv: *const MV,
        cost_list: *const core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_setup_quant")]
    fn av1_setup_quant(
        tx_size: TX_SIZE,
        use_optimize_b: core::ffi::c_int,
        xform_quant_idx: core::ffi::c_int,
        use_quant_b_adapt: core::ffi::c_int,
        qparam: *mut QUANT_PARAM,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_tf_info_get_filtered_buf")]
    fn av1_tf_info_get_filtered_buf(
        tf_info: *mut TEMPORAL_FILTER_INFO,
        gf_index: core::ffi::c_int,
        frame_diff: *mut FRAME_DIFF,
    ) -> *mut YV12_BUFFER_CONFIG;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_tpl_row_mt_sync_read_dummy")]
    fn av1_tpl_row_mt_sync_read_dummy(
        tpl_mt_sync: *mut AV1TplRowMultiThreadSync,
        r: core::ffi::c_int,
        c: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_tpl_row_mt_sync_write_dummy")]
    fn av1_tpl_row_mt_sync_write_dummy(
        tpl_mt_sync: *mut AV1TplRowMultiThreadSync,
        r: core::ffi::c_int,
        c: core::ffi::c_int,
        cols: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_tpl_row_mt_sync_read")]
    fn av1_tpl_row_mt_sync_read(
        tpl_mt_sync: *mut AV1TplRowMultiThreadSync,
        r: core::ffi::c_int,
        c: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_tpl_row_mt_sync_write")]
    fn av1_tpl_row_mt_sync_write(
        tpl_mt_sync: *mut AV1TplRowMultiThreadSync,
        r: core::ffi::c_int,
        c: core::ffi::c_int,
        cols: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_mc_flow_dispenser_mt")]
    fn av1_mc_flow_dispenser_mt(cpi: *mut AV1_COMP);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_configure_buffer_updates")]
    fn av1_configure_buffer_updates(
        cpi: *mut AV1_COMP,
        refresh_frame: *mut RefreshFrameInfo,
        type_0: FRAME_UPDATE_TYPE,
        refbuf_state: REFBUF_STATE,
        force_refresh_all: core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_get_refresh_frame_flags")]
    fn av1_get_refresh_frame_flags(
        cpi: *const AV1_COMP,
        frame_params: *const EncodeFrameParams,
        frame_update_type: FRAME_UPDATE_TYPE,
        gf_index: core::ffi::c_int,
        cur_disp_order: core::ffi::c_int,
        ref_frame_map_pairs: *mut RefFrameMapPair,
    ) -> core::ffi::c_int;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_get_refresh_ref_frame_map")]
    fn av1_get_refresh_ref_frame_map(
        refresh_frame_flags: core::ffi::c_int,
    ) -> core::ffi::c_int;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_get_ref_frames")]
    fn av1_get_ref_frames(
        ref_frame_map_pairs: *mut RefFrameMapPair,
        cur_frame_disp: core::ffi::c_int,
        cpi: *const AV1_COMP,
        gf_index: core::ffi::c_int,
        is_parallel_encode: core::ffi::c_int,
        remapped_ref_idx: *mut core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_quick_txfm")]
    fn av1_quick_txfm(
        use_hadamard: core::ffi::c_int,
        tx_size: TX_SIZE,
        bd_info: BitDepthInfo,
        src_diff: *const int16_t,
        src_stride: core::ffi::c_int,
        coeff: *mut tran_low_t,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_joint_motion_search")]
    fn av1_joint_motion_search(
        cpi: *const AV1_COMP,
        x: *mut MACROBLOCK,
        bsize: BLOCK_SIZE,
        cur_mv: *mut int_mv,
        mask: *const uint8_t,
        mask_stride: core::ffi::c_int,
        rate_mv: *mut core::ffi::c_int,
        allow_second_mv: core::ffi::c_int,
        joint_me_num_refine_iter: core::ffi::c_int,
        use_subpel_mv_cost_none: bool,
    ) -> core::ffi::c_int;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_enc_build_one_inter_predictor")]
    fn av1_enc_build_one_inter_predictor(
        dst: *mut uint8_t,
        dst_stride: core::ffi::c_int,
        src_mv: *const MV,
        inter_pred_params: *mut InterPredParams,
    );
}
#[repr(C)]
pub struct AVxWorkerImpl([u8; 0], core::marker::PhantomData<(*mut u8, core::marker::PhantomPinned)>);
#[repr(C)]
pub struct aom_denoise_and_model_t([u8; 0], core::marker::PhantomData<(*mut u8, core::marker::PhantomPinned)>);
pub type int8_t = i8;
pub type int16_t = i16;
pub type int32_t = i32;
pub type int64_t = i64;
pub type uint8_t = u8;
pub type uint16_t = u16;
pub type uint32_t = u32;
pub type uint64_t = u64;
pub type intptr_t = isize;
pub type uintptr_t = usize;
pub type ptrdiff_t = isize;
pub type size_t = usize;
pub type qm_val_t = uint8_t;
pub type tran_low_t = int32_t;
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
    pub c2rust_unnamed: C2RustUnnamed_11,
    pub c2rust_unnamed_0: C2RustUnnamed_9,
    pub c2rust_unnamed_1: C2RustUnnamed_7,
    pub c2rust_unnamed_2: C2RustUnnamed_5,
    pub c2rust_unnamed_3: C2RustUnnamed_3,
    pub c2rust_unnamed_4: C2RustUnnamed_1,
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
pub union C2RustUnnamed_1 {
    pub c2rust_unnamed: C2RustUnnamed_2,
    pub buffers: [*mut uint8_t; 3],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_2 {
    pub y_buffer: *mut uint8_t,
    pub u_buffer: *mut uint8_t,
    pub v_buffer: *mut uint8_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub union C2RustUnnamed_3 {
    pub c2rust_unnamed: C2RustUnnamed_4,
    pub strides: [core::ffi::c_int; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_4 {
    pub y_stride: core::ffi::c_int,
    pub uv_stride: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub union C2RustUnnamed_5 {
    pub c2rust_unnamed: C2RustUnnamed_6,
    pub crop_heights: [core::ffi::c_int; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_6 {
    pub y_crop_height: core::ffi::c_int,
    pub uv_crop_height: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub union C2RustUnnamed_7 {
    pub c2rust_unnamed: C2RustUnnamed_8,
    pub crop_widths: [core::ffi::c_int; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_8 {
    pub y_crop_width: core::ffi::c_int,
    pub uv_crop_width: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub union C2RustUnnamed_9 {
    pub c2rust_unnamed: C2RustUnnamed_10,
    pub heights: [core::ffi::c_int; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_10 {
    pub y_height: core::ffi::c_int,
    pub uv_height: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub union C2RustUnnamed_11 {
    pub c2rust_unnamed: C2RustUnnamed_12,
    pub widths: [core::ffi::c_int; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_12 {
    pub y_width: core::ffi::c_int,
    pub uv_width: core::ffi::c_int,
}
pub type YV12_BUFFER_CONFIG = yv12_buffer_config;
pub type C2RustUnnamed_13 = core::ffi::c_uint;
pub const TX_INVALID: C2RustUnnamed_13 = 255;
pub const TX_SIZES_LARGEST: C2RustUnnamed_13 = 4;
pub const TX_SIZES: C2RustUnnamed_13 = 5;
pub const TX_SIZES_ALL: C2RustUnnamed_13 = 19;
pub const TX_64X16: C2RustUnnamed_13 = 18;
pub const TX_16X64: C2RustUnnamed_13 = 17;
pub const TX_32X8: C2RustUnnamed_13 = 16;
pub const TX_8X32: C2RustUnnamed_13 = 15;
pub const TX_16X4: C2RustUnnamed_13 = 14;
pub const TX_4X16: C2RustUnnamed_13 = 13;
pub const TX_64X32: C2RustUnnamed_13 = 12;
pub const TX_32X64: C2RustUnnamed_13 = 11;
pub const TX_32X16: C2RustUnnamed_13 = 10;
pub const TX_16X32: C2RustUnnamed_13 = 9;
pub const TX_16X8: C2RustUnnamed_13 = 8;
pub const TX_8X16: C2RustUnnamed_13 = 7;
pub const TX_8X4: C2RustUnnamed_13 = 6;
pub const TX_4X8: C2RustUnnamed_13 = 5;
pub const TX_64X64: C2RustUnnamed_13 = 4;
pub const TX_32X32: C2RustUnnamed_13 = 3;
pub const TX_16X16: C2RustUnnamed_13 = 2;
pub const TX_8X8: C2RustUnnamed_13 = 1;
pub const TX_4X4: C2RustUnnamed_13 = 0;
pub type TX_SIZE = uint8_t;
pub type C2RustUnnamed_14 = core::ffi::c_uint;
pub const TX_TYPE_INVALID: C2RustUnnamed_14 = 255;
pub const DCT_ADST_TX_MASK: C2RustUnnamed_14 = 15;
pub const TX_TYPES: C2RustUnnamed_14 = 16;
pub const H_FLIPADST: C2RustUnnamed_14 = 15;
pub const V_FLIPADST: C2RustUnnamed_14 = 14;
pub const H_ADST: C2RustUnnamed_14 = 13;
pub const V_ADST: C2RustUnnamed_14 = 12;
pub const H_DCT: C2RustUnnamed_14 = 11;
pub const V_DCT: C2RustUnnamed_14 = 10;
pub const IDTX: C2RustUnnamed_14 = 9;
pub const FLIPADST_ADST: C2RustUnnamed_14 = 8;
pub const ADST_FLIPADST: C2RustUnnamed_14 = 7;
pub const FLIPADST_FLIPADST: C2RustUnnamed_14 = 6;
pub const DCT_FLIPADST: C2RustUnnamed_14 = 5;
pub const FLIPADST_DCT: C2RustUnnamed_14 = 4;
pub const ADST_ADST: C2RustUnnamed_14 = 3;
pub const DCT_ADST: C2RustUnnamed_14 = 2;
pub const ADST_DCT: C2RustUnnamed_14 = 1;
pub const DCT_DCT: C2RustUnnamed_14 = 0;
pub type TX_TYPE = uint8_t;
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
pub type C2RustUnnamed_15 = core::ffi::c_uint;
pub const AOM_REFFRAME_ALL: C2RustUnnamed_15 = 127;
pub const AOM_ALT_FLAG: C2RustUnnamed_15 = 64;
pub const AOM_ALT2_FLAG: C2RustUnnamed_15 = 32;
pub const AOM_BWD_FLAG: C2RustUnnamed_15 = 16;
pub const AOM_GOLD_FLAG: C2RustUnnamed_15 = 8;
pub const AOM_LAST3_FLAG: C2RustUnnamed_15 = 4;
pub const AOM_LAST2_FLAG: C2RustUnnamed_15 = 2;
pub const AOM_LAST_FLAG: C2RustUnnamed_15 = 1;
pub type PLANE_TYPE = uint8_t;
pub type C2RustUnnamed_16 = core::ffi::c_uint;
pub const INTRA_INVALID: C2RustUnnamed_16 = 25;
pub const INTRA_MODES: C2RustUnnamed_16 = 13;
pub const INTER_MODE_END: C2RustUnnamed_16 = 25;
pub const INTER_MODE_START: C2RustUnnamed_16 = 13;
pub const COMP_INTER_MODE_NUM: C2RustUnnamed_16 = 8;
pub const COMP_INTER_MODE_END: C2RustUnnamed_16 = 25;
pub const COMP_INTER_MODE_START: C2RustUnnamed_16 = 17;
pub const SINGLE_INTER_MODE_NUM: C2RustUnnamed_16 = 4;
pub const SINGLE_INTER_MODE_END: C2RustUnnamed_16 = 17;
pub const SINGLE_INTER_MODE_START: C2RustUnnamed_16 = 13;
pub const INTRA_MODE_NUM: C2RustUnnamed_16 = 13;
pub const DIR_MODE_END: C2RustUnnamed_16 = 9;
pub const DIR_MODE_START: C2RustUnnamed_16 = 1;
pub const INTRA_MODE_END: C2RustUnnamed_16 = 13;
pub const INTRA_MODE_START: C2RustUnnamed_16 = 0;
pub const PRED_MODE_INVALID: C2RustUnnamed_16 = 25;
pub const MB_MODE_COUNT: C2RustUnnamed_16 = 25;
pub const NEW_NEWMV: C2RustUnnamed_16 = 24;
pub const GLOBAL_GLOBALMV: C2RustUnnamed_16 = 23;
pub const NEW_NEARMV: C2RustUnnamed_16 = 22;
pub const NEAR_NEWMV: C2RustUnnamed_16 = 21;
pub const NEW_NEARESTMV: C2RustUnnamed_16 = 20;
pub const NEAREST_NEWMV: C2RustUnnamed_16 = 19;
pub const NEAR_NEARMV: C2RustUnnamed_16 = 18;
pub const NEAREST_NEARESTMV: C2RustUnnamed_16 = 17;
pub const NEWMV: C2RustUnnamed_16 = 16;
pub const GLOBALMV: C2RustUnnamed_16 = 15;
pub const NEARMV: C2RustUnnamed_16 = 14;
pub const NEARESTMV: C2RustUnnamed_16 = 13;
pub const PAETH_PRED: C2RustUnnamed_16 = 12;
pub const SMOOTH_H_PRED: C2RustUnnamed_16 = 11;
pub const SMOOTH_V_PRED: C2RustUnnamed_16 = 10;
pub const SMOOTH_PRED: C2RustUnnamed_16 = 9;
pub const D67_PRED: C2RustUnnamed_16 = 8;
pub const D203_PRED: C2RustUnnamed_16 = 7;
pub const D157_PRED: C2RustUnnamed_16 = 6;
pub const D113_PRED: C2RustUnnamed_16 = 5;
pub const D135_PRED: C2RustUnnamed_16 = 4;
pub const D45_PRED: C2RustUnnamed_16 = 3;
pub const H_PRED: C2RustUnnamed_16 = 2;
pub const V_PRED: C2RustUnnamed_16 = 1;
pub const DC_PRED: C2RustUnnamed_16 = 0;
pub type PREDICTION_MODE = uint8_t;
pub type UV_PREDICTION_MODE = uint8_t;
pub type C2RustUnnamed_17 = core::ffi::c_uint;
pub const MOTION_MODES: C2RustUnnamed_17 = 3;
pub const WARPED_CAUSAL: C2RustUnnamed_17 = 2;
pub const OBMC_CAUSAL: C2RustUnnamed_17 = 1;
pub const SIMPLE_TRANSLATION: C2RustUnnamed_17 = 0;
pub type MOTION_MODE = uint8_t;
pub type INTERINTRA_MODE = uint8_t;
pub type COMPOUND_TYPE = uint8_t;
pub type C2RustUnnamed_18 = core::ffi::c_uint;
pub const FILTER_INTRA_MODES: C2RustUnnamed_18 = 5;
pub const FILTER_PAETH_PRED: C2RustUnnamed_18 = 4;
pub const FILTER_D157_PRED: C2RustUnnamed_18 = 3;
pub const FILTER_H_PRED: C2RustUnnamed_18 = 2;
pub const FILTER_V_PRED: C2RustUnnamed_18 = 1;
pub const FILTER_DC_PRED: C2RustUnnamed_18 = 0;
pub type FILTER_INTRA_MODE = uint8_t;
pub type AV1_LEVEL = uint8_t;
pub type TXFM_CONTEXT = uint8_t;
pub type C2RustUnnamed_19 = core::ffi::c_int;
pub const SINGLE_REFS: C2RustUnnamed_19 = 7;
pub const BWD_REFS: C2RustUnnamed_19 = 3;
pub const FWD_REFS: C2RustUnnamed_19 = 4;
pub const INTER_REFS_PER_FRAME: C2RustUnnamed_19 = 7;
pub const EXTREF_FRAME: C2RustUnnamed_19 = 8;
pub const REF_FRAMES: C2RustUnnamed_19 = 8;
pub const ALTREF_FRAME: C2RustUnnamed_19 = 7;
pub const ALTREF2_FRAME: C2RustUnnamed_19 = 6;
pub const BWDREF_FRAME: C2RustUnnamed_19 = 5;
pub const GOLDEN_FRAME: C2RustUnnamed_19 = 4;
pub const LAST3_FRAME: C2RustUnnamed_19 = 3;
pub const LAST2_FRAME: C2RustUnnamed_19 = 2;
pub const LAST_FRAME: C2RustUnnamed_19 = 1;
pub const INTRA_FRAME: C2RustUnnamed_19 = 0;
pub const NONE_FRAME: C2RustUnnamed_19 = -1;
pub type C2RustUnnamed_20 = core::ffi::c_uint;
pub const UNIDIR_COMP_REFS: C2RustUnnamed_20 = 4;
pub const TOTAL_UNIDIR_COMP_REFS: C2RustUnnamed_20 = 9;
pub const ALTREF2_ALTREF_FRAMES: C2RustUnnamed_20 = 8;
pub const BWDREF_ALTREF2_FRAMES: C2RustUnnamed_20 = 7;
pub const LAST3_GOLDEN_FRAMES: C2RustUnnamed_20 = 6;
pub const LAST2_GOLDEN_FRAMES: C2RustUnnamed_20 = 5;
pub const LAST2_LAST3_FRAMES: C2RustUnnamed_20 = 4;
pub const BWDREF_ALTREF_FRAMES: C2RustUnnamed_20 = 3;
pub const LAST_GOLDEN_FRAMES: C2RustUnnamed_20 = 2;
pub const LAST_LAST3_FRAMES: C2RustUnnamed_20 = 1;
pub const LAST_LAST2_FRAMES: C2RustUnnamed_20 = 0;
pub type MV_REFERENCE_FRAME = int8_t;
pub type RestorationType = core::ffi::c_uint;
pub const RESTORE_TYPES: RestorationType = 4;
pub const RESTORE_SWITCHABLE_TYPES: RestorationType = 3;
pub const RESTORE_SWITCHABLE: RestorationType = 3;
pub const RESTORE_SGRPROJ: RestorationType = 2;
pub const RESTORE_WIENER: RestorationType = 1;
pub const RESTORE_NONE: RestorationType = 0;
pub type FILE = libc::FILE;
pub type aom_cdf_prob = uint16_t;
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
pub type C2RustUnnamed_21 = core::ffi::c_uint;
pub const USE_8_TAPS: C2RustUnnamed_21 = 3;
pub const USE_4_TAPS: C2RustUnnamed_21 = 2;
pub const USE_2_TAPS: C2RustUnnamed_21 = 1;
pub const USE_2_TAPS_ORIG: C2RustUnnamed_21 = 0;
pub type SUBPEL_SEARCH_TYPE = uint8_t;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct InterpFilterParams {
    pub filter_ptr: *const int16_t,
    pub taps: uint16_t,
    pub interp_filter: InterpFilter,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct SCAN_ORDER {
    pub scan: *const int16_t,
    pub iscan: *const int16_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct ConvolveParams {
    pub do_average: core::ffi::c_int,
    pub dst: *mut CONV_BUF_TYPE,
    pub dst_stride: core::ffi::c_int,
    pub round_0: core::ffi::c_int,
    pub round_1: core::ffi::c_int,
    pub plane: core::ffi::c_int,
    pub is_compound: core::ffi::c_int,
    pub use_dist_wtd_comp_avg: core::ffi::c_int,
    pub fwd_offset: core::ffi::c_int,
    pub bck_offset: core::ffi::c_int,
}
pub type C2RustUnnamed_22 = core::ffi::c_uint;
pub const FRAME_TYPES: C2RustUnnamed_22 = 4;
pub const S_FRAME: C2RustUnnamed_22 = 3;
pub const INTRA_ONLY_FRAME: C2RustUnnamed_22 = 2;
pub const INTER_FRAME: C2RustUnnamed_22 = 1;
pub const KEY_FRAME: C2RustUnnamed_22 = 0;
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
pub struct BitDepthInfo {
    pub bit_depth: core::ffi::c_int,
    pub use_highbitdepth_buf: core::ffi::c_int,
}
pub type float_t = core::ffi::c_float;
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
pub type AV1LfSync = AV1LfSyncData;
pub type AV1LrSync = AV1LrSyncData;
pub type AV1CdefWorkerData = AV1CdefWorker;
pub type AV1CdefSync = AV1CdefSyncData;
pub type C2RustUnnamed_23 = core::ffi::c_uint;
pub const ALLINTRA: C2RustUnnamed_23 = 2;
pub const REALTIME: C2RustUnnamed_23 = 1;
pub const GOOD: C2RustUnnamed_23 = 0;
pub type MODE = uint8_t;
pub type SEARCH_METHODS = uint8_t;
pub type WARP_SEARCH_METHOD = uint8_t;
pub type MACROBLOCK_PLANE = macroblock_plane;
pub type MACROBLOCK = macroblock;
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
pub struct TokenList {
    pub start: *mut TokenExtra,
    pub count: core::ffi::c_uint,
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
pub type C2RustUnnamed_24 = core::ffi::c_uint;
pub const MAX_STAGES: C2RustUnnamed_24 = 2;
pub const LAP_STAGE: C2RustUnnamed_24 = 1;
pub const ENCODE_STAGE: C2RustUnnamed_24 = 0;
pub type C2RustUnnamed_25 = core::ffi::c_uint;
pub const FRAME_UPDATE_TYPES: C2RustUnnamed_25 = 7;
pub const INTNL_ARF_UPDATE: C2RustUnnamed_25 = 6;
pub const INTNL_OVERLAY_UPDATE: C2RustUnnamed_25 = 5;
pub const OVERLAY_UPDATE: C2RustUnnamed_25 = 4;
pub const ARF_UPDATE: C2RustUnnamed_25 = 3;
pub const GF_UPDATE: C2RustUnnamed_25 = 2;
pub const LF_UPDATE: C2RustUnnamed_25 = 1;
pub const KF_UPDATE: C2RustUnnamed_25 = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct EncodeFrameParams {
    pub error_resilient_mode: core::ffi::c_int,
    pub frame_type: FRAME_TYPE,
    pub primary_ref_frame: core::ffi::c_int,
    pub order_offset: core::ffi::c_int,
    pub show_frame: core::ffi::c_int,
    pub refresh_frame_flags: core::ffi::c_int,
    pub show_existing_frame: core::ffi::c_int,
    pub existing_fb_idx_to_show: core::ffi::c_int,
    pub ref_frame_flags: core::ffi::c_int,
    pub remapped_ref_idx: [core::ffi::c_int; 8],
    pub refresh_frame: RefreshFrameInfo,
    pub speed: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct QUANT_PARAM {
    pub log_scale: core::ffi::c_int,
    pub tx_size: TX_SIZE,
    pub qmatrix: *const qm_val_t,
    pub iqmatrix: *const qm_val_t,
    pub use_quant_b_adapt: core::ffi::c_int,
    pub use_optimize_b: core::ffi::c_int,
    pub xform_quant_idx: core::ffi::c_int,
}
pub type C2RustUnnamed_26 = core::ffi::c_uint;
pub const MV_COST_NONE: C2RustUnnamed_26 = 4;
pub const MV_COST_L1_HDRES: C2RustUnnamed_26 = 3;
pub const MV_COST_L1_MIDRES: C2RustUnnamed_26 = 2;
pub const MV_COST_L1_LOWRES: C2RustUnnamed_26 = 1;
pub const MV_COST_ENTROPY: C2RustUnnamed_26 = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct FULLPEL_MOTION_SEARCH_PARAMS {
    pub bsize: BLOCK_SIZE,
    pub vfp: *const aom_variance_fn_ptr_t,
    pub ms_buffers: MSBuffers,
    pub search_method: SEARCH_METHODS,
    pub search_sites: *const search_site_config,
    pub mv_limits: FullMvLimits,
    pub run_mesh_search: core::ffi::c_int,
    pub prune_mesh_search: core::ffi::c_int,
    pub mesh_search_mv_diff_threshold: core::ffi::c_int,
    pub force_mesh_thresh: core::ffi::c_int,
    pub mesh_patterns: [*const MESH_PATTERN; 2],
    pub fine_search_interval: core::ffi::c_int,
    pub is_intra_mode: core::ffi::c_int,
    pub fast_obmc_search: core::ffi::c_int,
    pub mv_cost_params: MV_COST_PARAMS,
    pub sdf: aom_sad_fn_t,
    pub sdx4df: aom_sad_multi_d_fn_t,
    pub sdx3df: aom_sad_multi_d_fn_t,
}
pub type C2RustUnnamed_27 = core::ffi::c_uint;
pub const FULL_PEL: C2RustUnnamed_27 = 3;
pub const HALF_PEL: C2RustUnnamed_27 = 2;
pub const QUARTER_PEL: C2RustUnnamed_27 = 1;
pub const EIGHTH_PEL: C2RustUnnamed_27 = 0;
pub type C2RustUnnamed_28 = core::ffi::c_uint;
pub const AV1_XFORM_QUANT_TYPES: C2RustUnnamed_28 = 4;
pub const AV1_XFORM_QUANT_SKIP_QUANT: C2RustUnnamed_28 = 3;
pub const AV1_XFORM_QUANT_DC: C2RustUnnamed_28 = 2;
pub const AV1_XFORM_QUANT_B: C2RustUnnamed_28 = 1;
pub const AV1_XFORM_QUANT_FP: C2RustUnnamed_28 = 0;
pub type C2RustUnnamed_29 = core::ffi::c_uint;
pub const SUBPEL_SEARCH_METHODS: C2RustUnnamed_29 = 3;
pub const SUBPEL_TREE_PRUNED_MORE: C2RustUnnamed_29 = 2;
pub const SUBPEL_TREE_PRUNED: C2RustUnnamed_29 = 1;
pub const SUBPEL_TREE: C2RustUnnamed_29 = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct RefFrameMapPair {
    pub pyr_level: core::ffi::c_int,
    pub disp_order: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct InterPredParams {
    pub mode: InterPredMode,
    pub comp_mode: InterCompMode,
    pub warp_params: WarpedMotionParams,
    pub conv_params: ConvolveParams,
    pub interp_filter_params: [*const InterpFilterParams; 2],
    pub block_width: core::ffi::c_int,
    pub block_height: core::ffi::c_int,
    pub pix_row: core::ffi::c_int,
    pub pix_col: core::ffi::c_int,
    pub ref_frame_buf: buf_2d,
    pub subsampling_x: core::ffi::c_int,
    pub subsampling_y: core::ffi::c_int,
    pub scale_factors: *const scale_factors,
    pub bit_depth: core::ffi::c_int,
    pub use_hbd_buf: core::ffi::c_int,
    pub mask_comp: INTERINTER_COMPOUND_DATA,
    pub sb_type: BLOCK_SIZE,
    pub is_intrabc: core::ffi::c_int,
    pub top: core::ffi::c_int,
    pub left: core::ffi::c_int,
}
pub type InterCompMode = core::ffi::c_uint;
pub const MASK_COMP: InterCompMode = 2;
pub const UNIFORM_COMP: InterCompMode = 1;
pub const UNIFORM_SINGLE: InterCompMode = 0;
pub type InterPredMode = core::ffi::c_uint;
pub const WARP_PRED: InterPredMode = 1;
pub const TRANSLATION_PRED: InterPredMode = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct center_mv_t {
    pub mv: int_mv,
    pub sad: core::ffi::c_int,
}
pub const SS_CFG_SRC: C2RustUnnamed_31 = 0;
pub const SS_CFG_LOOKAHEAD: C2RustUnnamed_31 = 1;
pub const NO_AQ: C2RustUnnamed_30 = 0;
pub type C2RustUnnamed_30 = core::ffi::c_uint;
pub const AQ_MODE_COUNT: C2RustUnnamed_30 = 4;
pub const CYCLIC_REFRESH_AQ: C2RustUnnamed_30 = 3;
pub const COMPLEXITY_AQ: C2RustUnnamed_30 = 2;
pub const VARIANCE_AQ: C2RustUnnamed_30 = 1;
pub type C2RustUnnamed_31 = core::ffi::c_uint;
pub const SS_CFG_TOTAL: C2RustUnnamed_31 = 3;
pub const SS_CFG_FPF: C2RustUnnamed_31 = 2;
pub const INT_MAX: core::ffi::c_int = __INT_MAX__;
pub const UINT_MAX: core::ffi::c_uint = (__INT_MAX__ as core::ffi::c_uint)
    .wrapping_mul(2 as core::ffi::c_uint)
    .wrapping_add(1 as core::ffi::c_uint);
pub const INT32_MAX: core::ffi::c_int = 2147483647 as core::ffi::c_int;
pub const UINT32_MAX: core::ffi::c_uint = 4294967295 as core::ffi::c_uint;
pub const NULL: *mut core::ffi::c_void = 0 as *mut core::ffi::c_void;
pub const true_0: core::ffi::c_int = 1 as core::ffi::c_int;
pub const false_0: core::ffi::c_int = 0 as core::ffi::c_int;
#[inline]
unsafe extern "C-unwind" fn clamp(
    mut value: core::ffi::c_int,
    mut low: core::ffi::c_int,
    mut high: core::ffi::c_int,
) -> core::ffi::c_int {
    return if value < low { low } else if value > high { high } else { value };
}
pub const AOM_INTERP_EXTEND: core::ffi::c_int = 4 as core::ffi::c_int;
pub const AOM_BORDER_IN_PIXELS: core::ffi::c_int = 288 as core::ffi::c_int;
pub const YV12_FLAG_HIGHBITDEPTH: core::ffi::c_int = 8 as core::ffi::c_int;
pub const MAX_SB_SIZE_LOG2: core::ffi::c_int = 7 as core::ffi::c_int;
pub const MAX_SB_SIZE: core::ffi::c_int = (1 as core::ffi::c_int) << MAX_SB_SIZE_LOG2;
pub const MI_SIZE_LOG2: core::ffi::c_int = 2 as core::ffi::c_int;
pub const MI_SIZE: core::ffi::c_int = (1 as core::ffi::c_int) << MI_SIZE_LOG2;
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
static mut mi_size_high_log2: [uint8_t; 22] = [
    0 as core::ffi::c_int as uint8_t,
    1 as core::ffi::c_int as uint8_t,
    0 as core::ffi::c_int as uint8_t,
    1 as core::ffi::c_int as uint8_t,
    2 as core::ffi::c_int as uint8_t,
    1 as core::ffi::c_int as uint8_t,
    2 as core::ffi::c_int as uint8_t,
    3 as core::ffi::c_int as uint8_t,
    2 as core::ffi::c_int as uint8_t,
    3 as core::ffi::c_int as uint8_t,
    4 as core::ffi::c_int as uint8_t,
    3 as core::ffi::c_int as uint8_t,
    4 as core::ffi::c_int as uint8_t,
    5 as core::ffi::c_int as uint8_t,
    4 as core::ffi::c_int as uint8_t,
    5 as core::ffi::c_int as uint8_t,
    2 as core::ffi::c_int as uint8_t,
    0 as core::ffi::c_int as uint8_t,
    3 as core::ffi::c_int as uint8_t,
    1 as core::ffi::c_int as uint8_t,
    4 as core::ffi::c_int as uint8_t,
    2 as core::ffi::c_int as uint8_t,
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
static mut block_size_wide: [uint8_t; 22] = [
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
    32 as core::ffi::c_int as uint8_t,
    64 as core::ffi::c_int as uint8_t,
    64 as core::ffi::c_int as uint8_t,
    64 as core::ffi::c_int as uint8_t,
    128 as core::ffi::c_int as uint8_t,
    128 as core::ffi::c_int as uint8_t,
    4 as core::ffi::c_int as uint8_t,
    16 as core::ffi::c_int as uint8_t,
    8 as core::ffi::c_int as uint8_t,
    32 as core::ffi::c_int as uint8_t,
    16 as core::ffi::c_int as uint8_t,
    64 as core::ffi::c_int as uint8_t,
];
static mut block_size_high: [uint8_t; 22] = [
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
    64 as core::ffi::c_int as uint8_t,
    32 as core::ffi::c_int as uint8_t,
    64 as core::ffi::c_int as uint8_t,
    128 as core::ffi::c_int as uint8_t,
    64 as core::ffi::c_int as uint8_t,
    128 as core::ffi::c_int as uint8_t,
    16 as core::ffi::c_int as uint8_t,
    4 as core::ffi::c_int as uint8_t,
    32 as core::ffi::c_int as uint8_t,
    8 as core::ffi::c_int as uint8_t,
    64 as core::ffi::c_int as uint8_t,
    16 as core::ffi::c_int as uint8_t,
];
static mut num_pels_log2_lookup: [uint8_t; 22] = [
    4 as core::ffi::c_int as uint8_t,
    5 as core::ffi::c_int as uint8_t,
    5 as core::ffi::c_int as uint8_t,
    6 as core::ffi::c_int as uint8_t,
    7 as core::ffi::c_int as uint8_t,
    7 as core::ffi::c_int as uint8_t,
    8 as core::ffi::c_int as uint8_t,
    9 as core::ffi::c_int as uint8_t,
    9 as core::ffi::c_int as uint8_t,
    10 as core::ffi::c_int as uint8_t,
    11 as core::ffi::c_int as uint8_t,
    11 as core::ffi::c_int as uint8_t,
    12 as core::ffi::c_int as uint8_t,
    13 as core::ffi::c_int as uint8_t,
    13 as core::ffi::c_int as uint8_t,
    14 as core::ffi::c_int as uint8_t,
    6 as core::ffi::c_int as uint8_t,
    6 as core::ffi::c_int as uint8_t,
    8 as core::ffi::c_int as uint8_t,
    8 as core::ffi::c_int as uint8_t,
    10 as core::ffi::c_int as uint8_t,
    10 as core::ffi::c_int as uint8_t,
];
static mut max_txsize_lookup: [TX_SIZE; 22] = [
    TX_4X4 as core::ffi::c_int as TX_SIZE,
    TX_4X4 as core::ffi::c_int as TX_SIZE,
    TX_4X4 as core::ffi::c_int as TX_SIZE,
    TX_8X8 as core::ffi::c_int as TX_SIZE,
    TX_8X8 as core::ffi::c_int as TX_SIZE,
    TX_8X8 as core::ffi::c_int as TX_SIZE,
    TX_16X16 as core::ffi::c_int as TX_SIZE,
    TX_16X16 as core::ffi::c_int as TX_SIZE,
    TX_16X16 as core::ffi::c_int as TX_SIZE,
    TX_32X32 as core::ffi::c_int as TX_SIZE,
    TX_32X32 as core::ffi::c_int as TX_SIZE,
    TX_32X32 as core::ffi::c_int as TX_SIZE,
    TX_64X64 as core::ffi::c_int as TX_SIZE,
    TX_64X64 as core::ffi::c_int as TX_SIZE,
    TX_64X64 as core::ffi::c_int as TX_SIZE,
    TX_64X64 as core::ffi::c_int as TX_SIZE,
    TX_4X4 as core::ffi::c_int as TX_SIZE,
    TX_4X4 as core::ffi::c_int as TX_SIZE,
    TX_8X8 as core::ffi::c_int as TX_SIZE,
    TX_8X8 as core::ffi::c_int as TX_SIZE,
    TX_16X16 as core::ffi::c_int as TX_SIZE,
    TX_16X16 as core::ffi::c_int as TX_SIZE,
];
static mut max_txsize_rect_lookup: [TX_SIZE; 22] = [
    TX_4X4 as core::ffi::c_int as TX_SIZE,
    TX_4X8 as core::ffi::c_int as TX_SIZE,
    TX_8X4 as core::ffi::c_int as TX_SIZE,
    TX_8X8 as core::ffi::c_int as TX_SIZE,
    TX_8X16 as core::ffi::c_int as TX_SIZE,
    TX_16X8 as core::ffi::c_int as TX_SIZE,
    TX_16X16 as core::ffi::c_int as TX_SIZE,
    TX_16X32 as core::ffi::c_int as TX_SIZE,
    TX_32X16 as core::ffi::c_int as TX_SIZE,
    TX_32X32 as core::ffi::c_int as TX_SIZE,
    TX_32X64 as core::ffi::c_int as TX_SIZE,
    TX_64X32 as core::ffi::c_int as TX_SIZE,
    TX_64X64 as core::ffi::c_int as TX_SIZE,
    TX_64X64 as core::ffi::c_int as TX_SIZE,
    TX_64X64 as core::ffi::c_int as TX_SIZE,
    TX_64X64 as core::ffi::c_int as TX_SIZE,
    TX_4X16 as core::ffi::c_int as TX_SIZE,
    TX_16X4 as core::ffi::c_int as TX_SIZE,
    TX_8X32 as core::ffi::c_int as TX_SIZE,
    TX_32X8 as core::ffi::c_int as TX_SIZE,
    TX_16X64 as core::ffi::c_int as TX_SIZE,
    TX_64X16 as core::ffi::c_int as TX_SIZE,
];
static mut tx_size_high_unit: [core::ffi::c_int; 19] = [
    1 as core::ffi::c_int,
    2 as core::ffi::c_int,
    4 as core::ffi::c_int,
    8 as core::ffi::c_int,
    16 as core::ffi::c_int,
    2 as core::ffi::c_int,
    1 as core::ffi::c_int,
    4 as core::ffi::c_int,
    2 as core::ffi::c_int,
    8 as core::ffi::c_int,
    4 as core::ffi::c_int,
    16 as core::ffi::c_int,
    8 as core::ffi::c_int,
    4 as core::ffi::c_int,
    1 as core::ffi::c_int,
    8 as core::ffi::c_int,
    2 as core::ffi::c_int,
    16 as core::ffi::c_int,
    4 as core::ffi::c_int,
];
static mut txsize_to_bsize: [BLOCK_SIZE; 19] = [
    BLOCK_4X4,
    BLOCK_8X8,
    BLOCK_16X16,
    BLOCK_32X32,
    BLOCK_64X64,
    BLOCK_4X8,
    BLOCK_8X4,
    BLOCK_8X16,
    BLOCK_16X8,
    BLOCK_16X32,
    BLOCK_32X16,
    BLOCK_32X64,
    BLOCK_64X32,
    BLOCK_4X16,
    BLOCK_16X4,
    BLOCK_8X32,
    BLOCK_32X8,
    BLOCK_16X64,
    BLOCK_64X16,
];
#[inline]
unsafe extern "C-unwind" fn get_msb(mut n: core::ffi::c_uint) -> core::ffi::c_int {
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(n != 0 as core::ffi::c_uint)
    {
        crate::platform::ferrisma_assert_fail(
            b"n != 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_ports/bitops.h\0" as *const u8
                as *const core::ffi::c_char,
            43 as core::ffi::c_uint,
            (::core::mem::transmute::<[u8; 8], [core::ffi::c_char; 8]>(*b"get_msb\0"))
                .as_ptr(),
        );
    } else {};
    return 31 as core::ffi::c_int ^ n.leading_zeros() as i32;
}
pub const MAXQ: core::ffi::c_int = 255 as core::ffi::c_int;
pub const FILTER_BITS: core::ffi::c_int = 7 as core::ffi::c_int;
pub const SUBPEL_TAPS: core::ffi::c_int = 8 as core::ffi::c_int;
pub const SCALE_SUBPEL_BITS: core::ffi::c_int = 10 as core::ffi::c_int;
pub const INVALID_MV: core::ffi::c_uint = 0x80008000 as core::ffi::c_uint;
#[inline]
unsafe extern "C-unwind" fn get_fullmv_from_mv(mut subpel_mv: *const MV) -> FULLPEL_MV {
    let full_mv: FULLPEL_MV = {
        let mut init = fullpel_mv {
            row: ((*subpel_mv).row as core::ffi::c_int + 3 as core::ffi::c_int
                + ((*subpel_mv).row as core::ffi::c_int >= 0 as core::ffi::c_int)
                    as core::ffi::c_int >> 3 as core::ffi::c_int) as int16_t,
            col: ((*subpel_mv).col as core::ffi::c_int + 3 as core::ffi::c_int
                + ((*subpel_mv).col as core::ffi::c_int >= 0 as core::ffi::c_int)
                    as core::ffi::c_int >> 3 as core::ffi::c_int) as int16_t,
        };
        init
    };
    return full_mv;
}
#[inline]
unsafe extern "C-unwind" fn get_mv_from_fullmv(mut full_mv: *const FULLPEL_MV) -> MV {
    let subpel_mv: MV = {
        let mut init = mv {
            row: ((*full_mv).row as core::ffi::c_int * 8 as core::ffi::c_int) as int16_t,
            col: ((*full_mv).col as core::ffi::c_int * 8 as core::ffi::c_int) as int16_t,
        };
        init
    };
    return subpel_mv;
}
#[inline]
unsafe extern "C-unwind" fn clamp_fullmv(
    mut mv: *mut FULLPEL_MV,
    mut mv_limits: *const FullMvLimits,
) {
    (*mv).col = clamp(
        (*mv).col as core::ffi::c_int,
        (*mv_limits).col_min,
        (*mv_limits).col_max,
    ) as int16_t;
    (*mv).row = clamp(
        (*mv).row as core::ffi::c_int,
        (*mv_limits).row_min,
        (*mv_limits).row_max,
    ) as int16_t;
}
#[inline]
unsafe extern "C-unwind" fn av1_broadcast_interp_filter(
    mut filter: InterpFilter,
) -> int_interpfilters {
    let mut filters: int_interpfilters = int_interpfilters { as_int: 0 };
    filters.as_filters.x_filter = filter as uint16_t;
    filters.as_filters.y_filter = filter as uint16_t;
    return filters;
}
static mut av1_bilinear_filters: crate::platform::Aligned256<[InterpKernel; 16]> = crate::platform::Aligned256([
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        128 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        120 as core::ffi::c_int as int16_t,
        8 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        112 as core::ffi::c_int as int16_t,
        16 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        104 as core::ffi::c_int as int16_t,
        24 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        96 as core::ffi::c_int as int16_t,
        32 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        88 as core::ffi::c_int as int16_t,
        40 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        80 as core::ffi::c_int as int16_t,
        48 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        72 as core::ffi::c_int as int16_t,
        56 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        64 as core::ffi::c_int as int16_t,
        64 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        56 as core::ffi::c_int as int16_t,
        72 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        48 as core::ffi::c_int as int16_t,
        80 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        40 as core::ffi::c_int as int16_t,
        88 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        32 as core::ffi::c_int as int16_t,
        96 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        24 as core::ffi::c_int as int16_t,
        104 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        16 as core::ffi::c_int as int16_t,
        112 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        8 as core::ffi::c_int as int16_t,
        120 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
]);
static mut av1_sub_pel_filters_8: crate::platform::Aligned256<[InterpKernel; 16]> = crate::platform::Aligned256([
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        128 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        2 as core::ffi::c_int as int16_t,
        -(6 as core::ffi::c_int) as int16_t,
        126 as core::ffi::c_int as int16_t,
        8 as core::ffi::c_int as int16_t,
        -(2 as core::ffi::c_int) as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        2 as core::ffi::c_int as int16_t,
        -(10 as core::ffi::c_int) as int16_t,
        122 as core::ffi::c_int as int16_t,
        18 as core::ffi::c_int as int16_t,
        -(4 as core::ffi::c_int) as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        2 as core::ffi::c_int as int16_t,
        -(12 as core::ffi::c_int) as int16_t,
        116 as core::ffi::c_int as int16_t,
        28 as core::ffi::c_int as int16_t,
        -(8 as core::ffi::c_int) as int16_t,
        2 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        2 as core::ffi::c_int as int16_t,
        -(14 as core::ffi::c_int) as int16_t,
        110 as core::ffi::c_int as int16_t,
        38 as core::ffi::c_int as int16_t,
        -(10 as core::ffi::c_int) as int16_t,
        2 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        2 as core::ffi::c_int as int16_t,
        -(14 as core::ffi::c_int) as int16_t,
        102 as core::ffi::c_int as int16_t,
        48 as core::ffi::c_int as int16_t,
        -(12 as core::ffi::c_int) as int16_t,
        2 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        2 as core::ffi::c_int as int16_t,
        -(16 as core::ffi::c_int) as int16_t,
        94 as core::ffi::c_int as int16_t,
        58 as core::ffi::c_int as int16_t,
        -(12 as core::ffi::c_int) as int16_t,
        2 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        2 as core::ffi::c_int as int16_t,
        -(14 as core::ffi::c_int) as int16_t,
        84 as core::ffi::c_int as int16_t,
        66 as core::ffi::c_int as int16_t,
        -(12 as core::ffi::c_int) as int16_t,
        2 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        2 as core::ffi::c_int as int16_t,
        -(14 as core::ffi::c_int) as int16_t,
        76 as core::ffi::c_int as int16_t,
        76 as core::ffi::c_int as int16_t,
        -(14 as core::ffi::c_int) as int16_t,
        2 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        2 as core::ffi::c_int as int16_t,
        -(12 as core::ffi::c_int) as int16_t,
        66 as core::ffi::c_int as int16_t,
        84 as core::ffi::c_int as int16_t,
        -(14 as core::ffi::c_int) as int16_t,
        2 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        2 as core::ffi::c_int as int16_t,
        -(12 as core::ffi::c_int) as int16_t,
        58 as core::ffi::c_int as int16_t,
        94 as core::ffi::c_int as int16_t,
        -(16 as core::ffi::c_int) as int16_t,
        2 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        2 as core::ffi::c_int as int16_t,
        -(12 as core::ffi::c_int) as int16_t,
        48 as core::ffi::c_int as int16_t,
        102 as core::ffi::c_int as int16_t,
        -(14 as core::ffi::c_int) as int16_t,
        2 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        2 as core::ffi::c_int as int16_t,
        -(10 as core::ffi::c_int) as int16_t,
        38 as core::ffi::c_int as int16_t,
        110 as core::ffi::c_int as int16_t,
        -(14 as core::ffi::c_int) as int16_t,
        2 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        2 as core::ffi::c_int as int16_t,
        -(8 as core::ffi::c_int) as int16_t,
        28 as core::ffi::c_int as int16_t,
        116 as core::ffi::c_int as int16_t,
        -(12 as core::ffi::c_int) as int16_t,
        2 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        -(4 as core::ffi::c_int) as int16_t,
        18 as core::ffi::c_int as int16_t,
        122 as core::ffi::c_int as int16_t,
        -(10 as core::ffi::c_int) as int16_t,
        2 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        -(2 as core::ffi::c_int) as int16_t,
        8 as core::ffi::c_int as int16_t,
        126 as core::ffi::c_int as int16_t,
        -(6 as core::ffi::c_int) as int16_t,
        2 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
]);
static mut av1_sub_pel_filters_8sharp: crate::platform::Aligned256<[InterpKernel; 16]> = crate::platform::Aligned256([
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        128 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        -(2 as core::ffi::c_int) as int16_t,
        2 as core::ffi::c_int as int16_t,
        -(6 as core::ffi::c_int) as int16_t,
        126 as core::ffi::c_int as int16_t,
        8 as core::ffi::c_int as int16_t,
        -(2 as core::ffi::c_int) as int16_t,
        2 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        -(2 as core::ffi::c_int) as int16_t,
        6 as core::ffi::c_int as int16_t,
        -(12 as core::ffi::c_int) as int16_t,
        124 as core::ffi::c_int as int16_t,
        16 as core::ffi::c_int as int16_t,
        -(6 as core::ffi::c_int) as int16_t,
        4 as core::ffi::c_int as int16_t,
        -(2 as core::ffi::c_int) as int16_t,
    ],
    [
        -(2 as core::ffi::c_int) as int16_t,
        8 as core::ffi::c_int as int16_t,
        -(18 as core::ffi::c_int) as int16_t,
        120 as core::ffi::c_int as int16_t,
        26 as core::ffi::c_int as int16_t,
        -(10 as core::ffi::c_int) as int16_t,
        6 as core::ffi::c_int as int16_t,
        -(2 as core::ffi::c_int) as int16_t,
    ],
    [
        -(4 as core::ffi::c_int) as int16_t,
        10 as core::ffi::c_int as int16_t,
        -(22 as core::ffi::c_int) as int16_t,
        116 as core::ffi::c_int as int16_t,
        38 as core::ffi::c_int as int16_t,
        -(14 as core::ffi::c_int) as int16_t,
        6 as core::ffi::c_int as int16_t,
        -(2 as core::ffi::c_int) as int16_t,
    ],
    [
        -(4 as core::ffi::c_int) as int16_t,
        10 as core::ffi::c_int as int16_t,
        -(22 as core::ffi::c_int) as int16_t,
        108 as core::ffi::c_int as int16_t,
        48 as core::ffi::c_int as int16_t,
        -(18 as core::ffi::c_int) as int16_t,
        8 as core::ffi::c_int as int16_t,
        -(2 as core::ffi::c_int) as int16_t,
    ],
    [
        -(4 as core::ffi::c_int) as int16_t,
        10 as core::ffi::c_int as int16_t,
        -(24 as core::ffi::c_int) as int16_t,
        100 as core::ffi::c_int as int16_t,
        60 as core::ffi::c_int as int16_t,
        -(20 as core::ffi::c_int) as int16_t,
        8 as core::ffi::c_int as int16_t,
        -(2 as core::ffi::c_int) as int16_t,
    ],
    [
        -(4 as core::ffi::c_int) as int16_t,
        10 as core::ffi::c_int as int16_t,
        -(24 as core::ffi::c_int) as int16_t,
        90 as core::ffi::c_int as int16_t,
        70 as core::ffi::c_int as int16_t,
        -(22 as core::ffi::c_int) as int16_t,
        10 as core::ffi::c_int as int16_t,
        -(2 as core::ffi::c_int) as int16_t,
    ],
    [
        -(4 as core::ffi::c_int) as int16_t,
        12 as core::ffi::c_int as int16_t,
        -(24 as core::ffi::c_int) as int16_t,
        80 as core::ffi::c_int as int16_t,
        80 as core::ffi::c_int as int16_t,
        -(24 as core::ffi::c_int) as int16_t,
        12 as core::ffi::c_int as int16_t,
        -(4 as core::ffi::c_int) as int16_t,
    ],
    [
        -(2 as core::ffi::c_int) as int16_t,
        10 as core::ffi::c_int as int16_t,
        -(22 as core::ffi::c_int) as int16_t,
        70 as core::ffi::c_int as int16_t,
        90 as core::ffi::c_int as int16_t,
        -(24 as core::ffi::c_int) as int16_t,
        10 as core::ffi::c_int as int16_t,
        -(4 as core::ffi::c_int) as int16_t,
    ],
    [
        -(2 as core::ffi::c_int) as int16_t,
        8 as core::ffi::c_int as int16_t,
        -(20 as core::ffi::c_int) as int16_t,
        60 as core::ffi::c_int as int16_t,
        100 as core::ffi::c_int as int16_t,
        -(24 as core::ffi::c_int) as int16_t,
        10 as core::ffi::c_int as int16_t,
        -(4 as core::ffi::c_int) as int16_t,
    ],
    [
        -(2 as core::ffi::c_int) as int16_t,
        8 as core::ffi::c_int as int16_t,
        -(18 as core::ffi::c_int) as int16_t,
        48 as core::ffi::c_int as int16_t,
        108 as core::ffi::c_int as int16_t,
        -(22 as core::ffi::c_int) as int16_t,
        10 as core::ffi::c_int as int16_t,
        -(4 as core::ffi::c_int) as int16_t,
    ],
    [
        -(2 as core::ffi::c_int) as int16_t,
        6 as core::ffi::c_int as int16_t,
        -(14 as core::ffi::c_int) as int16_t,
        38 as core::ffi::c_int as int16_t,
        116 as core::ffi::c_int as int16_t,
        -(22 as core::ffi::c_int) as int16_t,
        10 as core::ffi::c_int as int16_t,
        -(4 as core::ffi::c_int) as int16_t,
    ],
    [
        -(2 as core::ffi::c_int) as int16_t,
        6 as core::ffi::c_int as int16_t,
        -(10 as core::ffi::c_int) as int16_t,
        26 as core::ffi::c_int as int16_t,
        120 as core::ffi::c_int as int16_t,
        -(18 as core::ffi::c_int) as int16_t,
        8 as core::ffi::c_int as int16_t,
        -(2 as core::ffi::c_int) as int16_t,
    ],
    [
        -(2 as core::ffi::c_int) as int16_t,
        4 as core::ffi::c_int as int16_t,
        -(6 as core::ffi::c_int) as int16_t,
        16 as core::ffi::c_int as int16_t,
        124 as core::ffi::c_int as int16_t,
        -(12 as core::ffi::c_int) as int16_t,
        6 as core::ffi::c_int as int16_t,
        -(2 as core::ffi::c_int) as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        2 as core::ffi::c_int as int16_t,
        -(2 as core::ffi::c_int) as int16_t,
        8 as core::ffi::c_int as int16_t,
        126 as core::ffi::c_int as int16_t,
        -(6 as core::ffi::c_int) as int16_t,
        2 as core::ffi::c_int as int16_t,
        -(2 as core::ffi::c_int) as int16_t,
    ],
]);
static mut av1_sub_pel_filters_8smooth: crate::platform::Aligned256<[InterpKernel; 16]> = crate::platform::Aligned256([
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        128 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        2 as core::ffi::c_int as int16_t,
        28 as core::ffi::c_int as int16_t,
        62 as core::ffi::c_int as int16_t,
        34 as core::ffi::c_int as int16_t,
        2 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        26 as core::ffi::c_int as int16_t,
        62 as core::ffi::c_int as int16_t,
        36 as core::ffi::c_int as int16_t,
        4 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        22 as core::ffi::c_int as int16_t,
        62 as core::ffi::c_int as int16_t,
        40 as core::ffi::c_int as int16_t,
        4 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        20 as core::ffi::c_int as int16_t,
        60 as core::ffi::c_int as int16_t,
        42 as core::ffi::c_int as int16_t,
        6 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        18 as core::ffi::c_int as int16_t,
        58 as core::ffi::c_int as int16_t,
        44 as core::ffi::c_int as int16_t,
        8 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        16 as core::ffi::c_int as int16_t,
        56 as core::ffi::c_int as int16_t,
        46 as core::ffi::c_int as int16_t,
        10 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        -(2 as core::ffi::c_int) as int16_t,
        16 as core::ffi::c_int as int16_t,
        54 as core::ffi::c_int as int16_t,
        48 as core::ffi::c_int as int16_t,
        12 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        -(2 as core::ffi::c_int) as int16_t,
        14 as core::ffi::c_int as int16_t,
        52 as core::ffi::c_int as int16_t,
        52 as core::ffi::c_int as int16_t,
        14 as core::ffi::c_int as int16_t,
        -(2 as core::ffi::c_int) as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        12 as core::ffi::c_int as int16_t,
        48 as core::ffi::c_int as int16_t,
        54 as core::ffi::c_int as int16_t,
        16 as core::ffi::c_int as int16_t,
        -(2 as core::ffi::c_int) as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        10 as core::ffi::c_int as int16_t,
        46 as core::ffi::c_int as int16_t,
        56 as core::ffi::c_int as int16_t,
        16 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        8 as core::ffi::c_int as int16_t,
        44 as core::ffi::c_int as int16_t,
        58 as core::ffi::c_int as int16_t,
        18 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        6 as core::ffi::c_int as int16_t,
        42 as core::ffi::c_int as int16_t,
        60 as core::ffi::c_int as int16_t,
        20 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        4 as core::ffi::c_int as int16_t,
        40 as core::ffi::c_int as int16_t,
        62 as core::ffi::c_int as int16_t,
        22 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        4 as core::ffi::c_int as int16_t,
        36 as core::ffi::c_int as int16_t,
        62 as core::ffi::c_int as int16_t,
        26 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        2 as core::ffi::c_int as int16_t,
        34 as core::ffi::c_int as int16_t,
        62 as core::ffi::c_int as int16_t,
        28 as core::ffi::c_int as int16_t,
        2 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
]);
static mut av1_sub_pel_filters_12sharp: crate::platform::Aligned256<[[int16_t; 12]; 16]> = crate::platform::Aligned256([
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        128 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        1 as core::ffi::c_int as int16_t,
        -(2 as core::ffi::c_int) as int16_t,
        3 as core::ffi::c_int as int16_t,
        -(7 as core::ffi::c_int) as int16_t,
        127 as core::ffi::c_int as int16_t,
        8 as core::ffi::c_int as int16_t,
        -(4 as core::ffi::c_int) as int16_t,
        2 as core::ffi::c_int as int16_t,
        -(1 as core::ffi::c_int) as int16_t,
        1 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        -(1 as core::ffi::c_int) as int16_t,
        2 as core::ffi::c_int as int16_t,
        -(3 as core::ffi::c_int) as int16_t,
        6 as core::ffi::c_int as int16_t,
        -(13 as core::ffi::c_int) as int16_t,
        124 as core::ffi::c_int as int16_t,
        18 as core::ffi::c_int as int16_t,
        -(8 as core::ffi::c_int) as int16_t,
        4 as core::ffi::c_int as int16_t,
        -(2 as core::ffi::c_int) as int16_t,
        2 as core::ffi::c_int as int16_t,
        -(1 as core::ffi::c_int) as int16_t,
    ],
    [
        -(1 as core::ffi::c_int) as int16_t,
        3 as core::ffi::c_int as int16_t,
        -(4 as core::ffi::c_int) as int16_t,
        8 as core::ffi::c_int as int16_t,
        -(18 as core::ffi::c_int) as int16_t,
        120 as core::ffi::c_int as int16_t,
        28 as core::ffi::c_int as int16_t,
        -(12 as core::ffi::c_int) as int16_t,
        7 as core::ffi::c_int as int16_t,
        -(4 as core::ffi::c_int) as int16_t,
        2 as core::ffi::c_int as int16_t,
        -(1 as core::ffi::c_int) as int16_t,
    ],
    [
        -(1 as core::ffi::c_int) as int16_t,
        3 as core::ffi::c_int as int16_t,
        -(6 as core::ffi::c_int) as int16_t,
        10 as core::ffi::c_int as int16_t,
        -(21 as core::ffi::c_int) as int16_t,
        115 as core::ffi::c_int as int16_t,
        38 as core::ffi::c_int as int16_t,
        -(15 as core::ffi::c_int) as int16_t,
        8 as core::ffi::c_int as int16_t,
        -(5 as core::ffi::c_int) as int16_t,
        3 as core::ffi::c_int as int16_t,
        -(1 as core::ffi::c_int) as int16_t,
    ],
    [
        -(2 as core::ffi::c_int) as int16_t,
        4 as core::ffi::c_int as int16_t,
        -(6 as core::ffi::c_int) as int16_t,
        12 as core::ffi::c_int as int16_t,
        -(24 as core::ffi::c_int) as int16_t,
        108 as core::ffi::c_int as int16_t,
        49 as core::ffi::c_int as int16_t,
        -(18 as core::ffi::c_int) as int16_t,
        10 as core::ffi::c_int as int16_t,
        -(6 as core::ffi::c_int) as int16_t,
        3 as core::ffi::c_int as int16_t,
        -(2 as core::ffi::c_int) as int16_t,
    ],
    [
        -(2 as core::ffi::c_int) as int16_t,
        4 as core::ffi::c_int as int16_t,
        -(7 as core::ffi::c_int) as int16_t,
        13 as core::ffi::c_int as int16_t,
        -(25 as core::ffi::c_int) as int16_t,
        100 as core::ffi::c_int as int16_t,
        60 as core::ffi::c_int as int16_t,
        -(21 as core::ffi::c_int) as int16_t,
        11 as core::ffi::c_int as int16_t,
        -(7 as core::ffi::c_int) as int16_t,
        4 as core::ffi::c_int as int16_t,
        -(2 as core::ffi::c_int) as int16_t,
    ],
    [
        -(2 as core::ffi::c_int) as int16_t,
        4 as core::ffi::c_int as int16_t,
        -(7 as core::ffi::c_int) as int16_t,
        13 as core::ffi::c_int as int16_t,
        -(26 as core::ffi::c_int) as int16_t,
        91 as core::ffi::c_int as int16_t,
        71 as core::ffi::c_int as int16_t,
        -(24 as core::ffi::c_int) as int16_t,
        13 as core::ffi::c_int as int16_t,
        -(7 as core::ffi::c_int) as int16_t,
        4 as core::ffi::c_int as int16_t,
        -(2 as core::ffi::c_int) as int16_t,
    ],
    [
        -(2 as core::ffi::c_int) as int16_t,
        4 as core::ffi::c_int as int16_t,
        -(7 as core::ffi::c_int) as int16_t,
        13 as core::ffi::c_int as int16_t,
        -(25 as core::ffi::c_int) as int16_t,
        81 as core::ffi::c_int as int16_t,
        81 as core::ffi::c_int as int16_t,
        -(25 as core::ffi::c_int) as int16_t,
        13 as core::ffi::c_int as int16_t,
        -(7 as core::ffi::c_int) as int16_t,
        4 as core::ffi::c_int as int16_t,
        -(2 as core::ffi::c_int) as int16_t,
    ],
    [
        -(2 as core::ffi::c_int) as int16_t,
        4 as core::ffi::c_int as int16_t,
        -(7 as core::ffi::c_int) as int16_t,
        13 as core::ffi::c_int as int16_t,
        -(24 as core::ffi::c_int) as int16_t,
        71 as core::ffi::c_int as int16_t,
        91 as core::ffi::c_int as int16_t,
        -(26 as core::ffi::c_int) as int16_t,
        13 as core::ffi::c_int as int16_t,
        -(7 as core::ffi::c_int) as int16_t,
        4 as core::ffi::c_int as int16_t,
        -(2 as core::ffi::c_int) as int16_t,
    ],
    [
        -(2 as core::ffi::c_int) as int16_t,
        4 as core::ffi::c_int as int16_t,
        -(7 as core::ffi::c_int) as int16_t,
        11 as core::ffi::c_int as int16_t,
        -(21 as core::ffi::c_int) as int16_t,
        60 as core::ffi::c_int as int16_t,
        100 as core::ffi::c_int as int16_t,
        -(25 as core::ffi::c_int) as int16_t,
        13 as core::ffi::c_int as int16_t,
        -(7 as core::ffi::c_int) as int16_t,
        4 as core::ffi::c_int as int16_t,
        -(2 as core::ffi::c_int) as int16_t,
    ],
    [
        -(2 as core::ffi::c_int) as int16_t,
        3 as core::ffi::c_int as int16_t,
        -(6 as core::ffi::c_int) as int16_t,
        10 as core::ffi::c_int as int16_t,
        -(18 as core::ffi::c_int) as int16_t,
        49 as core::ffi::c_int as int16_t,
        108 as core::ffi::c_int as int16_t,
        -(24 as core::ffi::c_int) as int16_t,
        12 as core::ffi::c_int as int16_t,
        -(6 as core::ffi::c_int) as int16_t,
        4 as core::ffi::c_int as int16_t,
        -(2 as core::ffi::c_int) as int16_t,
    ],
    [
        -(1 as core::ffi::c_int) as int16_t,
        3 as core::ffi::c_int as int16_t,
        -(5 as core::ffi::c_int) as int16_t,
        8 as core::ffi::c_int as int16_t,
        -(15 as core::ffi::c_int) as int16_t,
        38 as core::ffi::c_int as int16_t,
        115 as core::ffi::c_int as int16_t,
        -(21 as core::ffi::c_int) as int16_t,
        10 as core::ffi::c_int as int16_t,
        -(6 as core::ffi::c_int) as int16_t,
        3 as core::ffi::c_int as int16_t,
        -(1 as core::ffi::c_int) as int16_t,
    ],
    [
        -(1 as core::ffi::c_int) as int16_t,
        2 as core::ffi::c_int as int16_t,
        -(4 as core::ffi::c_int) as int16_t,
        7 as core::ffi::c_int as int16_t,
        -(12 as core::ffi::c_int) as int16_t,
        28 as core::ffi::c_int as int16_t,
        120 as core::ffi::c_int as int16_t,
        -(18 as core::ffi::c_int) as int16_t,
        8 as core::ffi::c_int as int16_t,
        -(4 as core::ffi::c_int) as int16_t,
        3 as core::ffi::c_int as int16_t,
        -(1 as core::ffi::c_int) as int16_t,
    ],
    [
        -(1 as core::ffi::c_int) as int16_t,
        2 as core::ffi::c_int as int16_t,
        -(2 as core::ffi::c_int) as int16_t,
        4 as core::ffi::c_int as int16_t,
        -(8 as core::ffi::c_int) as int16_t,
        18 as core::ffi::c_int as int16_t,
        124 as core::ffi::c_int as int16_t,
        -(13 as core::ffi::c_int) as int16_t,
        6 as core::ffi::c_int as int16_t,
        -(3 as core::ffi::c_int) as int16_t,
        2 as core::ffi::c_int as int16_t,
        -(1 as core::ffi::c_int) as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        1 as core::ffi::c_int as int16_t,
        -(1 as core::ffi::c_int) as int16_t,
        2 as core::ffi::c_int as int16_t,
        -(4 as core::ffi::c_int) as int16_t,
        8 as core::ffi::c_int as int16_t,
        127 as core::ffi::c_int as int16_t,
        -(7 as core::ffi::c_int) as int16_t,
        3 as core::ffi::c_int as int16_t,
        -(2 as core::ffi::c_int) as int16_t,
        1 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
]);
static mut av1_interp_filter_params_list: [InterpFilterParams; 5] = unsafe {
    [
        {
            let mut init = InterpFilterParams {
                filter_ptr: core::ptr::addr_of!(av1_sub_pel_filters_8.0).cast::<InterpKernel>() as *const int16_t,
                taps: SUBPEL_TAPS as uint16_t,
                interp_filter: EIGHTTAP_REGULAR,
            };
            init
        },
        {
            let mut init = InterpFilterParams {
                filter_ptr: core::ptr::addr_of!(av1_sub_pel_filters_8smooth.0).cast::<InterpKernel>() as *const int16_t,
                taps: SUBPEL_TAPS as uint16_t,
                interp_filter: EIGHTTAP_SMOOTH,
            };
            init
        },
        {
            let mut init = InterpFilterParams {
                filter_ptr: core::ptr::addr_of!(av1_sub_pel_filters_8sharp.0).cast::<InterpKernel>() as *const int16_t,
                taps: SUBPEL_TAPS as uint16_t,
                interp_filter: MULTITAP_SHARP,
            };
            init
        },
        {
            let mut init = InterpFilterParams {
                filter_ptr: core::ptr::addr_of!(av1_bilinear_filters.0).cast::<InterpKernel>() as *const int16_t,
                taps: SUBPEL_TAPS as uint16_t,
                interp_filter: BILINEAR,
            };
            init
        },
        {
            let mut init = InterpFilterParams {
                filter_ptr: core::ptr::addr_of!(av1_sub_pel_filters_12sharp.0).cast::<[int16_t; 12]>() as *const int16_t,
                taps: 12 as uint16_t,
                interp_filter: MULTITAP_SHARP2,
            };
            init
        },
    ]
};
static mut av1_intrabc_bilinear_filter: crate::platform::Aligned256<[int16_t; 32]> = crate::platform::Aligned256([
    128 as core::ffi::c_int as int16_t,
    0 as core::ffi::c_int as int16_t,
    0 as core::ffi::c_int as int16_t,
    0 as core::ffi::c_int as int16_t,
    0 as core::ffi::c_int as int16_t,
    0 as core::ffi::c_int as int16_t,
    0 as core::ffi::c_int as int16_t,
    0 as core::ffi::c_int as int16_t,
    0 as core::ffi::c_int as int16_t,
    0 as core::ffi::c_int as int16_t,
    0 as core::ffi::c_int as int16_t,
    0 as core::ffi::c_int as int16_t,
    0 as core::ffi::c_int as int16_t,
    0 as core::ffi::c_int as int16_t,
    0 as core::ffi::c_int as int16_t,
    0 as core::ffi::c_int as int16_t,
    64 as core::ffi::c_int as int16_t,
    64 as core::ffi::c_int as int16_t,
    0 as core::ffi::c_int as int16_t,
    0 as core::ffi::c_int as int16_t,
    0 as core::ffi::c_int as int16_t,
    0 as core::ffi::c_int as int16_t,
    0 as core::ffi::c_int as int16_t,
    0 as core::ffi::c_int as int16_t,
    0 as core::ffi::c_int as int16_t,
    0 as core::ffi::c_int as int16_t,
    0 as core::ffi::c_int as int16_t,
    0 as core::ffi::c_int as int16_t,
    0 as core::ffi::c_int as int16_t,
    0 as core::ffi::c_int as int16_t,
    0 as core::ffi::c_int as int16_t,
    0 as core::ffi::c_int as int16_t,
]);
static mut av1_intrabc_filter_params: InterpFilterParams = unsafe {
    {
        let mut init = InterpFilterParams {
            filter_ptr: core::ptr::addr_of!(av1_intrabc_bilinear_filter.0).cast::<int16_t>(),
            taps: 2 as uint16_t,
            interp_filter: BILINEAR,
        };
        init
    }
};
static mut av1_sub_pel_filters_4: crate::platform::Aligned256<[InterpKernel; 16]> = crate::platform::Aligned256([
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        128 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        -(4 as core::ffi::c_int) as int16_t,
        126 as core::ffi::c_int as int16_t,
        8 as core::ffi::c_int as int16_t,
        -(2 as core::ffi::c_int) as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        -(8 as core::ffi::c_int) as int16_t,
        122 as core::ffi::c_int as int16_t,
        18 as core::ffi::c_int as int16_t,
        -(4 as core::ffi::c_int) as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        -(10 as core::ffi::c_int) as int16_t,
        116 as core::ffi::c_int as int16_t,
        28 as core::ffi::c_int as int16_t,
        -(6 as core::ffi::c_int) as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        -(12 as core::ffi::c_int) as int16_t,
        110 as core::ffi::c_int as int16_t,
        38 as core::ffi::c_int as int16_t,
        -(8 as core::ffi::c_int) as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        -(12 as core::ffi::c_int) as int16_t,
        102 as core::ffi::c_int as int16_t,
        48 as core::ffi::c_int as int16_t,
        -(10 as core::ffi::c_int) as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        -(14 as core::ffi::c_int) as int16_t,
        94 as core::ffi::c_int as int16_t,
        58 as core::ffi::c_int as int16_t,
        -(10 as core::ffi::c_int) as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        -(12 as core::ffi::c_int) as int16_t,
        84 as core::ffi::c_int as int16_t,
        66 as core::ffi::c_int as int16_t,
        -(10 as core::ffi::c_int) as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        -(12 as core::ffi::c_int) as int16_t,
        76 as core::ffi::c_int as int16_t,
        76 as core::ffi::c_int as int16_t,
        -(12 as core::ffi::c_int) as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        -(10 as core::ffi::c_int) as int16_t,
        66 as core::ffi::c_int as int16_t,
        84 as core::ffi::c_int as int16_t,
        -(12 as core::ffi::c_int) as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        -(10 as core::ffi::c_int) as int16_t,
        58 as core::ffi::c_int as int16_t,
        94 as core::ffi::c_int as int16_t,
        -(14 as core::ffi::c_int) as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        -(10 as core::ffi::c_int) as int16_t,
        48 as core::ffi::c_int as int16_t,
        102 as core::ffi::c_int as int16_t,
        -(12 as core::ffi::c_int) as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        -(8 as core::ffi::c_int) as int16_t,
        38 as core::ffi::c_int as int16_t,
        110 as core::ffi::c_int as int16_t,
        -(12 as core::ffi::c_int) as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        -(6 as core::ffi::c_int) as int16_t,
        28 as core::ffi::c_int as int16_t,
        116 as core::ffi::c_int as int16_t,
        -(10 as core::ffi::c_int) as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        -(4 as core::ffi::c_int) as int16_t,
        18 as core::ffi::c_int as int16_t,
        122 as core::ffi::c_int as int16_t,
        -(8 as core::ffi::c_int) as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        -(2 as core::ffi::c_int) as int16_t,
        8 as core::ffi::c_int as int16_t,
        126 as core::ffi::c_int as int16_t,
        -(4 as core::ffi::c_int) as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
]);
static mut av1_sub_pel_filters_4smooth: crate::platform::Aligned256<[InterpKernel; 16]> = crate::platform::Aligned256([
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        128 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        30 as core::ffi::c_int as int16_t,
        62 as core::ffi::c_int as int16_t,
        34 as core::ffi::c_int as int16_t,
        2 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        26 as core::ffi::c_int as int16_t,
        62 as core::ffi::c_int as int16_t,
        36 as core::ffi::c_int as int16_t,
        4 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        22 as core::ffi::c_int as int16_t,
        62 as core::ffi::c_int as int16_t,
        40 as core::ffi::c_int as int16_t,
        4 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        20 as core::ffi::c_int as int16_t,
        60 as core::ffi::c_int as int16_t,
        42 as core::ffi::c_int as int16_t,
        6 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        18 as core::ffi::c_int as int16_t,
        58 as core::ffi::c_int as int16_t,
        44 as core::ffi::c_int as int16_t,
        8 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        16 as core::ffi::c_int as int16_t,
        56 as core::ffi::c_int as int16_t,
        46 as core::ffi::c_int as int16_t,
        10 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        14 as core::ffi::c_int as int16_t,
        54 as core::ffi::c_int as int16_t,
        48 as core::ffi::c_int as int16_t,
        12 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        12 as core::ffi::c_int as int16_t,
        52 as core::ffi::c_int as int16_t,
        52 as core::ffi::c_int as int16_t,
        12 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        12 as core::ffi::c_int as int16_t,
        48 as core::ffi::c_int as int16_t,
        54 as core::ffi::c_int as int16_t,
        14 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        10 as core::ffi::c_int as int16_t,
        46 as core::ffi::c_int as int16_t,
        56 as core::ffi::c_int as int16_t,
        16 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        8 as core::ffi::c_int as int16_t,
        44 as core::ffi::c_int as int16_t,
        58 as core::ffi::c_int as int16_t,
        18 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        6 as core::ffi::c_int as int16_t,
        42 as core::ffi::c_int as int16_t,
        60 as core::ffi::c_int as int16_t,
        20 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        4 as core::ffi::c_int as int16_t,
        40 as core::ffi::c_int as int16_t,
        62 as core::ffi::c_int as int16_t,
        22 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        4 as core::ffi::c_int as int16_t,
        36 as core::ffi::c_int as int16_t,
        62 as core::ffi::c_int as int16_t,
        26 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
    [
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        2 as core::ffi::c_int as int16_t,
        34 as core::ffi::c_int as int16_t,
        62 as core::ffi::c_int as int16_t,
        30 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
        0 as core::ffi::c_int as int16_t,
    ],
]);
static mut av1_interp_4tap: [InterpFilterParams; 4] = unsafe {
    [
        {
            let mut init = InterpFilterParams {
                filter_ptr: core::ptr::addr_of!(av1_sub_pel_filters_4.0).cast::<InterpKernel>() as *const int16_t,
                taps: SUBPEL_TAPS as uint16_t,
                interp_filter: EIGHTTAP_REGULAR,
            };
            init
        },
        {
            let mut init = InterpFilterParams {
                filter_ptr: core::ptr::addr_of!(av1_sub_pel_filters_4smooth.0).cast::<InterpKernel>() as *const int16_t,
                taps: SUBPEL_TAPS as uint16_t,
                interp_filter: EIGHTTAP_SMOOTH,
            };
            init
        },
        {
            let mut init = InterpFilterParams {
                filter_ptr: core::ptr::addr_of!(av1_sub_pel_filters_4.0).cast::<InterpKernel>() as *const int16_t,
                taps: SUBPEL_TAPS as uint16_t,
                interp_filter: EIGHTTAP_REGULAR,
            };
            init
        },
        {
            let mut init = InterpFilterParams {
                filter_ptr: core::ptr::addr_of!(av1_bilinear_filters.0).cast::<InterpKernel>() as *const int16_t,
                taps: SUBPEL_TAPS as uint16_t,
                interp_filter: BILINEAR,
            };
            init
        },
    ]
};
#[inline]
unsafe extern "C-unwind" fn av1_get_interp_filter_params_with_block_size(
    interp_filter: InterpFilter,
    w: core::ffi::c_int,
) -> *const InterpFilterParams {
    if w <= 4 as core::ffi::c_int
        && interp_filter as core::ffi::c_int != MULTITAP_SHARP2 as core::ffi::c_int
    {
        return &*core::ptr::addr_of!(av1_interp_4tap).cast::<InterpFilterParams>().offset(interp_filter as isize)
            as *const InterpFilterParams;
    }
    return &*core::ptr::addr_of!(av1_interp_filter_params_list).cast::<InterpFilterParams>().offset(interp_filter as isize)
        as *const InterpFilterParams;
}
pub const ROUND0_BITS: core::ffi::c_int = 3 as core::ffi::c_int;
pub const COMPOUND_ROUND1_BITS: core::ffi::c_int = 7 as core::ffi::c_int;
#[inline]
unsafe extern "C-unwind" fn get_conv_params_no_round(
    mut cmp_index: core::ffi::c_int,
    mut plane: core::ffi::c_int,
    mut dst: *mut CONV_BUF_TYPE,
    mut dst_stride: core::ffi::c_int,
    mut is_compound: core::ffi::c_int,
    mut bd: core::ffi::c_int,
) -> ConvolveParams {
    let mut conv_params: ConvolveParams = ConvolveParams {
        do_average: 0,
        dst: 0 as *mut CONV_BUF_TYPE,
        dst_stride: 0,
        round_0: 0,
        round_1: 0,
        plane: 0,
        is_compound: 0,
        use_dist_wtd_comp_avg: 0,
        fwd_offset: 0,
        bck_offset: 0,
    };
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(cmp_index == 0 || is_compound != 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(cmp_index, is_compound)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/convolve.h\0" as *const u8
                as *const core::ffi::c_char,
            73 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 25],
                [core::ffi::c_char; 25],
            >(*b"get_conv_params_no_round\0"))
                .as_ptr(),
        );
    } else {};
    conv_params.is_compound = is_compound;
    conv_params.use_dist_wtd_comp_avg = 0 as core::ffi::c_int;
    conv_params.round_0 = ROUND0_BITS;
    conv_params.round_1 = if is_compound != 0 {
        COMPOUND_ROUND1_BITS
    } else {
        2 as core::ffi::c_int * FILTER_BITS - conv_params.round_0
    };
    let intbufrange: core::ffi::c_int = bd + FILTER_BITS - conv_params.round_0
        + 2 as core::ffi::c_int;
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(!(bd < 12 as core::ffi::c_int) || intbufrange <= 16 as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(bd < 12, intbufrange <= 16)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/convolve.h\0" as *const u8
                as *const core::ffi::c_char,
            82 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 25],
                [core::ffi::c_char; 25],
            >(*b"get_conv_params_no_round\0"))
                .as_ptr(),
        );
    } else {};
    if intbufrange > 16 as core::ffi::c_int {
        conv_params.round_0 += intbufrange - 16 as core::ffi::c_int;
        if is_compound == 0 {
            conv_params.round_1 -= intbufrange - 16 as core::ffi::c_int;
        }
    }
    conv_params.dst = dst;
    conv_params.dst_stride = dst_stride;
    conv_params.plane = plane;
    conv_params.do_average = cmp_index;
    return conv_params;
}
#[inline]
unsafe extern "C-unwind" fn get_conv_params(
    mut do_average: core::ffi::c_int,
    mut plane: core::ffi::c_int,
    mut bd: core::ffi::c_int,
) -> ConvolveParams {
    return get_conv_params_no_round(
        do_average,
        plane,
        0 as *mut CONV_BUF_TYPE,
        0 as core::ffi::c_int,
        0 as core::ffi::c_int,
        bd,
    );
}
pub const SCALE_NUMERATOR: core::ffi::c_int = 8 as core::ffi::c_int;
pub const MAX_MB_PLANE: core::ffi::c_int = 3 as core::ffi::c_int;
#[inline]
unsafe extern "C-unwind" fn is_inter_mode(mut mode: PREDICTION_MODE) -> core::ffi::c_int {
    return (mode as core::ffi::c_int >= INTER_MODE_START as core::ffi::c_int
        && (mode as core::ffi::c_int) < INTER_MODE_END as core::ffi::c_int)
        as core::ffi::c_int;
}
#[inline]
unsafe extern "C-unwind" fn comp_ref0(mut ref_idx: core::ffi::c_int) -> MV_REFERENCE_FRAME {
    static mut lut: [MV_REFERENCE_FRAME; 9] = [
        LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
        LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
        LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
        BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
        LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
        LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
        LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
        BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
    ];
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !((::core::mem::size_of::<[MV_REFERENCE_FRAME; 9]>() as usize)
            .wrapping_div(::core::mem::size_of::<MV_REFERENCE_FRAME>() as usize)
            as core::ffi::c_int == TOTAL_UNIDIR_COMP_REFS as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"NELEMENTS(lut) == TOTAL_UNIDIR_COMP_REFS\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8
                as *const core::ffi::c_char,
            397 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 10],
                [core::ffi::c_char; 10],
            >(*b"comp_ref0\0"))
                .as_ptr(),
        );
    } else {};
    return lut[ref_idx as usize];
}
#[inline]
unsafe extern "C-unwind" fn comp_ref1(mut ref_idx: core::ffi::c_int) -> MV_REFERENCE_FRAME {
    static mut lut: [MV_REFERENCE_FRAME; 9] = [
        LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
        LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
        ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
        LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
        ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
    ];
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !((::core::mem::size_of::<[MV_REFERENCE_FRAME; 9]>() as usize)
            .wrapping_div(::core::mem::size_of::<MV_REFERENCE_FRAME>() as usize)
            as core::ffi::c_int == TOTAL_UNIDIR_COMP_REFS as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"NELEMENTS(lut) == TOTAL_UNIDIR_COMP_REFS\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8
                as *const core::ffi::c_char,
            413 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 10],
                [core::ffi::c_char; 10],
            >(*b"comp_ref1\0"))
                .as_ptr(),
        );
    } else {};
    return lut[ref_idx as usize];
}
#[inline]
unsafe extern "C-unwind" fn is_cur_buf_hbd(mut xd: *const MACROBLOCKD) -> core::ffi::c_int {
    return if (*(*xd).cur_buf).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        1 as core::ffi::c_int
    } else {
        0 as core::ffi::c_int
    };
}
#[inline]
unsafe extern "C-unwind" fn get_bit_depth_info(mut xd: *const MACROBLOCKD) -> BitDepthInfo {
    let mut bit_depth_info: BitDepthInfo = BitDepthInfo {
        bit_depth: 0,
        use_highbitdepth_buf: 0,
    };
    bit_depth_info.bit_depth = (*xd).bd;
    bit_depth_info.use_highbitdepth_buf = is_cur_buf_hbd(xd);
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(bit_depth_info.use_highbitdepth_buf != 0
            || bit_depth_info.bit_depth == 8 as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(!bit_depth_info.use_highbitdepth_buf, bit_depth_info.bit_depth == 8)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8
                as *const core::ffi::c_char,
            972 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 19],
                [core::ffi::c_char; 19],
            >(*b"get_bit_depth_info\0"))
                .as_ptr(),
        );
    } else {};
    return bit_depth_info;
}
pub const INVALID_IDX: core::ffi::c_int = -(1 as core::ffi::c_int);
#[inline]
unsafe extern "C-unwind" fn av1_num_planes(mut cm: *const AV1_COMMON) -> core::ffi::c_int {
    return if (*(*cm).seq_params).monochrome as core::ffi::c_int != 0 {
        1 as core::ffi::c_int
    } else {
        MAX_MB_PLANE
    };
}
#[inline]
unsafe extern "C-unwind" fn set_plane_n4(
    xd: *mut MACROBLOCKD,
    mut bw: core::ffi::c_int,
    mut bh: core::ffi::c_int,
    num_planes: core::ffi::c_int,
) {
    let mut i: core::ffi::c_int = 0;
    i = 0 as core::ffi::c_int;
    while i < num_planes {
        (*xd).plane[i as usize].width = (bw * MI_SIZE
            >> (*xd).plane[i as usize].subsampling_x) as uint8_t;
        (*xd).plane[i as usize].height = (bh * MI_SIZE
            >> (*xd).plane[i as usize].subsampling_y) as uint8_t;
        (*xd).plane[i as usize].width = (if (*xd).plane[i as usize].width
            as core::ffi::c_int > 4 as core::ffi::c_int
        {
            (*xd).plane[i as usize].width as core::ffi::c_int
        } else {
            4 as core::ffi::c_int
        }) as uint8_t;
        (*xd).plane[i as usize].height = (if (*xd).plane[i as usize].height
            as core::ffi::c_int > 4 as core::ffi::c_int
        {
            (*xd).plane[i as usize].height as core::ffi::c_int
        } else {
            4 as core::ffi::c_int
        }) as uint8_t;
        i += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn set_mi_row_col(
    mut xd: *mut MACROBLOCKD,
    tile: *const TileInfo,
    mut mi_row: core::ffi::c_int,
    mut bh: core::ffi::c_int,
    mut mi_col: core::ffi::c_int,
    mut bw: core::ffi::c_int,
    mut mi_rows: core::ffi::c_int,
    mut mi_cols: core::ffi::c_int,
) {
    (*xd).mb_to_top_edge = -(mi_row * ((1 as core::ffi::c_int) << 2 as core::ffi::c_int)
        * 8 as core::ffi::c_int);
    (*xd).mb_to_bottom_edge = (mi_rows - bh - mi_row)
        * ((1 as core::ffi::c_int) << 2 as core::ffi::c_int) * 8 as core::ffi::c_int;
    (*xd).mb_to_left_edge = -(mi_col * ((1 as core::ffi::c_int) << 2 as core::ffi::c_int)
        * 8 as core::ffi::c_int);
    (*xd).mb_to_right_edge = (mi_cols - bw - mi_col)
        * ((1 as core::ffi::c_int) << 2 as core::ffi::c_int) * 8 as core::ffi::c_int;
    (*xd).mi_row = mi_row;
    (*xd).mi_col = mi_col;
    (*xd).up_available = mi_row > (*tile).mi_row_start;
    let ss_x: core::ffi::c_int = (*xd)
        .plane[1 as core::ffi::c_int as usize]
        .subsampling_x;
    let ss_y: core::ffi::c_int = (*xd)
        .plane[1 as core::ffi::c_int as usize]
        .subsampling_y;
    (*xd).left_available = mi_col > (*tile).mi_col_start;
    (*xd).chroma_up_available = (*xd).up_available;
    (*xd).chroma_left_available = (*xd).left_available;
    if ss_x != 0
        && bw < mi_size_wide[BLOCK_8X8 as core::ffi::c_int as usize] as core::ffi::c_int
    {
        (*xd).chroma_left_available = mi_col - 1 as core::ffi::c_int
            > (*tile).mi_col_start;
    }
    if ss_y != 0
        && bh < mi_size_high[BLOCK_8X8 as core::ffi::c_int as usize] as core::ffi::c_int
    {
        (*xd).chroma_up_available = mi_row - 1 as core::ffi::c_int
            > (*tile).mi_row_start;
    }
    if (*xd).up_available {
        (*xd).above_mbmi = *((*xd).mi).offset(-(*xd).mi_stride as isize);
    } else {
        (*xd).above_mbmi = 0 as *mut MB_MODE_INFO;
    }
    if (*xd).left_available {
        (*xd).left_mbmi = *((*xd).mi).offset(-(1 as core::ffi::c_int) as isize);
    } else {
        (*xd).left_mbmi = 0 as *mut MB_MODE_INFO;
    }
    let chroma_ref: core::ffi::c_int = ((mi_row & 0x1 as core::ffi::c_int != 0
        || bh & 0x1 as core::ffi::c_int == 0 || ss_y == 0)
        && (mi_col & 0x1 as core::ffi::c_int != 0 || bw & 0x1 as core::ffi::c_int == 0
            || ss_x == 0)) as core::ffi::c_int;
    (*xd).is_chroma_ref = chroma_ref != 0;
    if chroma_ref != 0 {
        let mut base_mi: *mut *mut MB_MODE_INFO = &raw mut *((*xd).mi)
            .offset((-(mi_row & ss_y) * (*xd).mi_stride - (mi_col & ss_x)) as isize)
            as *mut *mut MB_MODE_INFO;
        let mut chroma_above_mi: *mut MB_MODE_INFO = if (*xd).chroma_up_available
            as core::ffi::c_int != 0
        {
            *base_mi.offset((-(*xd).mi_stride + ss_x) as isize)
        } else {
            0 as *mut MB_MODE_INFO
        };
        (*xd).chroma_above_mbmi = chroma_above_mi;
        let mut chroma_left_mi: *mut MB_MODE_INFO = if (*xd).chroma_left_available
            as core::ffi::c_int != 0
        {
            *base_mi.offset((ss_y * (*xd).mi_stride - 1 as core::ffi::c_int) as isize)
        } else {
            0 as *mut MB_MODE_INFO
        };
        (*xd).chroma_left_mbmi = chroma_left_mi;
    }
    (*xd).height = bh as uint8_t;
    (*xd).width = bw as uint8_t;
    (*xd).is_last_vertical_rect = 0 as core::ffi::c_int != 0;
    if ((*xd).width as core::ffi::c_int) < (*xd).height as core::ffi::c_int {
        if mi_col + (*xd).width as core::ffi::c_int
            & (*xd).height as core::ffi::c_int - 1 as core::ffi::c_int == 0
        {
            (*xd).is_last_vertical_rect = 1 as core::ffi::c_int != 0;
        }
    }
    (*xd).is_first_horizontal_rect = 0 as core::ffi::c_int != 0;
    if (*xd).width as core::ffi::c_int > (*xd).height as core::ffi::c_int {
        if mi_row & (*xd).width as core::ffi::c_int - 1 as core::ffi::c_int == 0 {
            (*xd).is_first_horizontal_rect = 1 as core::ffi::c_int != 0;
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn get_mi_grid_idx(
    mi_params: *const CommonModeInfoParams,
    mut mi_row: core::ffi::c_int,
    mut mi_col: core::ffi::c_int,
) -> core::ffi::c_int {
    return mi_row * (*mi_params).mi_stride + mi_col;
}
#[inline]
unsafe extern "C-unwind" fn get_alloc_mi_idx(
    mi_params: *const CommonModeInfoParams,
    mut mi_row: core::ffi::c_int,
    mut mi_col: core::ffi::c_int,
) -> core::ffi::c_int {
    let mi_alloc_size_1d: core::ffi::c_int = mi_size_wide[(*mi_params).mi_alloc_bsize
        as usize] as core::ffi::c_int;
    let mi_alloc_row: core::ffi::c_int = mi_row / mi_alloc_size_1d;
    let mi_alloc_col: core::ffi::c_int = mi_col / mi_alloc_size_1d;
    return mi_alloc_row * (*mi_params).mi_alloc_stride + mi_alloc_col;
}
#[inline]
unsafe extern "C-unwind" fn set_mi_offsets(
    mi_params: *const CommonModeInfoParams,
    xd: *mut MACROBLOCKD,
    mut mi_row: core::ffi::c_int,
    mut mi_col: core::ffi::c_int,
) {
    let mi_grid_idx: core::ffi::c_int = get_mi_grid_idx(mi_params, mi_row, mi_col)
        as core::ffi::c_int;
    let mi_alloc_idx: core::ffi::c_int = get_alloc_mi_idx(mi_params, mi_row, mi_col)
        as core::ffi::c_int;
    let fresh0 = &raw mut *((*mi_params).mi_grid_base).offset(mi_grid_idx as isize);
    *fresh0 = &raw mut *((*mi_params).mi_alloc).offset(mi_alloc_idx as isize)
        as *mut MB_MODE_INFO;
    (*xd).mi = ((*mi_params).mi_grid_base).offset(mi_grid_idx as isize);
    (*xd).tx_type_map = ((*mi_params).tx_type_map).offset(mi_grid_idx as isize)
        as *mut uint8_t;
    (*xd).tx_type_map_stride = (*mi_params).mi_stride;
}
#[inline]
unsafe extern "C-unwind" fn get_uni_comp_ref_idx(rf: *const MV_REFERENCE_FRAME) -> int8_t {
    if *rf.offset(1 as core::ffi::c_int as isize) as core::ffi::c_int
        <= INTRA_FRAME as core::ffi::c_int
    {
        return -(1 as core::ffi::c_int) as int8_t;
    }
    if (*rf.offset(0 as core::ffi::c_int as isize) as core::ffi::c_int)
        < BWDREF_FRAME as core::ffi::c_int
        && *rf.offset(1 as core::ffi::c_int as isize) as core::ffi::c_int
            >= BWDREF_FRAME as core::ffi::c_int
    {
        return -(1 as core::ffi::c_int) as int8_t;
    }
    let mut ref_idx: int8_t = 0 as int8_t;
    while (ref_idx as core::ffi::c_int) < TOTAL_UNIDIR_COMP_REFS as core::ffi::c_int {
        if *rf.offset(0 as core::ffi::c_int as isize) as core::ffi::c_int
            == comp_ref0(ref_idx as core::ffi::c_int) as core::ffi::c_int
            && *rf.offset(1 as core::ffi::c_int as isize) as core::ffi::c_int
                == comp_ref1(ref_idx as core::ffi::c_int) as core::ffi::c_int
        {
            return ref_idx;
        }
        ref_idx += 1;
    }
    return -(1 as core::ffi::c_int) as int8_t;
}
#[inline]
unsafe extern "C-unwind" fn av1_ref_frame_type(rf: *const MV_REFERENCE_FRAME) -> int8_t {
    if *rf.offset(1 as core::ffi::c_int as isize) as core::ffi::c_int
        > INTRA_FRAME as core::ffi::c_int
    {
        let uni_comp_ref_idx: int8_t = get_uni_comp_ref_idx(rf) as int8_t;
        if uni_comp_ref_idx as core::ffi::c_int >= 0 as core::ffi::c_int {
            if cfg!(debug_assertions) as core::ffi::c_int != 0
                && !((REF_FRAMES as core::ffi::c_int
                    + FWD_REFS as core::ffi::c_int * BWD_REFS as core::ffi::c_int
                    + uni_comp_ref_idx as core::ffi::c_int)
                    < REF_FRAMES as core::ffi::c_int
                        + (FWD_REFS as core::ffi::c_int * BWD_REFS as core::ffi::c_int
                            + TOTAL_UNIDIR_COMP_REFS as core::ffi::c_int))
            {
                crate::platform::ferrisma_assert_fail(
                    b"(REF_FRAMES + FWD_REFS * BWD_REFS + uni_comp_ref_idx) < MODE_CTX_REF_FRAMES\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/mvref_common.h\0" as *const u8
                        as *const core::ffi::c_char,
                    118 as core::ffi::c_uint,
                    (::core::mem::transmute::<
                        [u8; 19],
                        [core::ffi::c_char; 19],
                    >(*b"av1_ref_frame_type\0"))
                        .as_ptr(),
                );
            } else {};
            return (REF_FRAMES as core::ffi::c_int
                + FWD_REFS as core::ffi::c_int * BWD_REFS as core::ffi::c_int
                + uni_comp_ref_idx as core::ffi::c_int) as int8_t;
        } else {
            return (REF_FRAMES as core::ffi::c_int
                + (*rf.offset(0 as core::ffi::c_int as isize) as core::ffi::c_int
                    - LAST_FRAME as core::ffi::c_int)
                + (*rf.offset(1 as core::ffi::c_int as isize) as core::ffi::c_int
                    - BWDREF_FRAME as core::ffi::c_int) * FWD_REFS as core::ffi::c_int)
                as int8_t
        }
    }
    return *rf.offset(0 as core::ffi::c_int as isize);
}
pub const MAX_LAG_BUFFERS: core::ffi::c_int = 48 as core::ffi::c_int;
pub const MAX_GF_INTERVAL: core::ffi::c_int = 32 as core::ffi::c_int;
pub const MAX_ARF_LAYERS: core::ffi::c_int = 6 as core::ffi::c_int;
pub const AV1_PROB_COST_SHIFT: core::ffi::c_int = 9 as core::ffi::c_int;
pub const RDDIV_BITS: core::ffi::c_int = 7 as core::ffi::c_int;
#[inline]
unsafe extern "C-unwind" fn av1_set_error_per_bit(
    mut errorperbit: *mut core::ffi::c_int,
    mut rdmult: core::ffi::c_int,
) {
    *errorperbit = if rdmult >> 6 as core::ffi::c_int > 1 as core::ffi::c_int {
        rdmult >> 6 as core::ffi::c_int
    } else {
        1 as core::ffi::c_int
    };
}
#[inline]
unsafe extern "C-unwind" fn av1_set_mv_row_limits(
    mi_params: *const CommonModeInfoParams,
    mut mv_limits: *mut FullMvLimits,
    mut mi_row: core::ffi::c_int,
    mut mi_height: core::ffi::c_int,
    mut border: core::ffi::c_int,
) {
    let min1: core::ffi::c_int = -(mi_row * MI_SIZE + border
        - 2 as core::ffi::c_int * AOM_INTERP_EXTEND);
    let min2: core::ffi::c_int = -((mi_row + mi_height) * MI_SIZE
        + 2 as core::ffi::c_int * AOM_INTERP_EXTEND);
    (*mv_limits).row_min = if min1 > min2 { min1 } else { min2 };
    let max1: core::ffi::c_int = ((*mi_params).mi_rows - mi_row - mi_height) * MI_SIZE
        + border - 2 as core::ffi::c_int * AOM_INTERP_EXTEND;
    let max2: core::ffi::c_int = ((*mi_params).mi_rows - mi_row) * MI_SIZE
        + 2 as core::ffi::c_int * AOM_INTERP_EXTEND;
    (*mv_limits).row_max = if max1 < max2 { max1 } else { max2 };
}
#[inline]
unsafe extern "C-unwind" fn av1_set_mv_col_limits(
    mi_params: *const CommonModeInfoParams,
    mut mv_limits: *mut FullMvLimits,
    mut mi_col: core::ffi::c_int,
    mut mi_width: core::ffi::c_int,
    mut border: core::ffi::c_int,
) {
    let min1: core::ffi::c_int = -(mi_col * MI_SIZE + border
        - 2 as core::ffi::c_int * AOM_INTERP_EXTEND);
    let min2: core::ffi::c_int = -((mi_col + mi_width) * MI_SIZE
        + 2 as core::ffi::c_int * AOM_INTERP_EXTEND);
    (*mv_limits).col_min = if min1 > min2 { min1 } else { min2 };
    let max1: core::ffi::c_int = ((*mi_params).mi_cols - mi_col - mi_width) * MI_SIZE
        + border - 2 as core::ffi::c_int * AOM_INTERP_EXTEND;
    let max2: core::ffi::c_int = ((*mi_params).mi_cols - mi_col) * MI_SIZE
        + 2 as core::ffi::c_int * AOM_INTERP_EXTEND;
    (*mv_limits).col_max = if max1 < max2 { max1 } else { max2 };
}
#[inline]
unsafe extern "C-unwind" fn av1_is_subpelmv_in_range(
    mut mv_limits: *const SubpelMvLimits,
    mut mv: MV,
) -> core::ffi::c_int {
    return (mv.col as core::ffi::c_int >= (*mv_limits).col_min
        && mv.col as core::ffi::c_int <= (*mv_limits).col_max
        && mv.row as core::ffi::c_int >= (*mv_limits).row_min
        && mv.row as core::ffi::c_int <= (*mv_limits).row_max) as core::ffi::c_int;
}
#[inline]
unsafe extern "C-unwind" fn convert_length_to_bsize(
    mut length: core::ffi::c_int,
) -> BLOCK_SIZE {
    match length {
        64 => return BLOCK_64X64,
        32 => return BLOCK_32X32,
        16 => return BLOCK_16X16,
        8 => return BLOCK_8X8,
        4 => return BLOCK_4X4,
        _ => {
            if cfg!(debug_assertions) as core::ffi::c_int != 0
                && !(0 as core::ffi::c_int != 0
                    && !(b"Invalid block size for tpl model\0" as *const u8
                        as *const core::ffi::c_char)
                        .is_null())
            {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"Invalid block size for tpl model\"\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/tpl_model.h\0" as *const u8
                        as *const core::ffi::c_char,
                    51 as core::ffi::c_uint,
                    (::core::mem::transmute::<
                        [u8; 24],
                        [core::ffi::c_char; 24],
                    >(*b"convert_length_to_bsize\0"))
                        .as_ptr(),
                );
            } else {};
            return BLOCK_16X16;
        }
    };
}
pub const MAX_TPL_FRAME_IDX: core::ffi::c_int = 2 as core::ffi::c_int * MAX_LAG_BUFFERS;
pub const TPL_DEP_COST_SCALE_LOG2: core::ffi::c_int = 4 as core::ffi::c_int;
pub const TPL_EPSILON: core::ffi::c_double = 0.0000001f64;
#[inline]
unsafe extern "C-unwind" fn av1_use_tpl_for_extrc(mut ext_rc: *const AOM_EXT_RATECTRL) -> bool {
    return (*ext_rc).ready != 0 && ((*ext_rc).funcs.send_tpl_gop_stats).is_some();
}
#[inline]
unsafe extern "C-unwind" fn tpl_dealloc_temp_buffers(mut tpl_tmp_buffers: *mut TplBuffers) {
    aom_free((*tpl_tmp_buffers).predictor8 as *mut core::ffi::c_void);
    (*tpl_tmp_buffers).predictor8 = 0 as *mut uint8_t;
    aom_free((*tpl_tmp_buffers).src_diff as *mut core::ffi::c_void);
    (*tpl_tmp_buffers).src_diff = 0 as *mut int16_t;
    aom_free((*tpl_tmp_buffers).coeff as *mut core::ffi::c_void);
    (*tpl_tmp_buffers).coeff = 0 as *mut tran_low_t;
    aom_free((*tpl_tmp_buffers).qcoeff as *mut core::ffi::c_void);
    (*tpl_tmp_buffers).qcoeff = 0 as *mut tran_low_t;
    aom_free((*tpl_tmp_buffers).dqcoeff as *mut core::ffi::c_void);
    (*tpl_tmp_buffers).dqcoeff = 0 as *mut tran_low_t;
}
#[inline]
unsafe extern "C-unwind" fn tpl_alloc_temp_buffers(
    mut tpl_tmp_buffers: *mut TplBuffers,
    mut tpl_bsize_1d: uint8_t,
) -> bool {
    let tpl_block_pels: core::ffi::c_int = tpl_bsize_1d as core::ffi::c_int
        * tpl_bsize_1d as core::ffi::c_int;
    (*tpl_tmp_buffers).predictor8 = aom_memalign(
        32 as size_t,
        ((tpl_block_pels * 2 as core::ffi::c_int) as size_t)
            .wrapping_mul(::core::mem::size_of::<uint8_t>() as size_t),
    ) as *mut uint8_t;
    (*tpl_tmp_buffers).src_diff = aom_memalign(
        32 as size_t,
        (tpl_block_pels as size_t)
            .wrapping_mul(::core::mem::size_of::<int16_t>() as size_t),
    ) as *mut int16_t;
    (*tpl_tmp_buffers).coeff = aom_memalign(
        32 as size_t,
        (tpl_block_pels as size_t)
            .wrapping_mul(::core::mem::size_of::<tran_low_t>() as size_t),
    ) as *mut tran_low_t;
    (*tpl_tmp_buffers).qcoeff = aom_memalign(
        32 as size_t,
        (tpl_block_pels as size_t)
            .wrapping_mul(::core::mem::size_of::<tran_low_t>() as size_t),
    ) as *mut tran_low_t;
    (*tpl_tmp_buffers).dqcoeff = aom_memalign(
        32 as size_t,
        (tpl_block_pels as size_t)
            .wrapping_mul(::core::mem::size_of::<tran_low_t>() as size_t),
    ) as *mut tran_low_t;
    if !(!((*tpl_tmp_buffers).predictor8).is_null()
        && !((*tpl_tmp_buffers).src_diff).is_null()
        && !((*tpl_tmp_buffers).coeff).is_null()
        && !((*tpl_tmp_buffers).qcoeff).is_null()
        && !((*tpl_tmp_buffers).dqcoeff).is_null())
    {
        tpl_dealloc_temp_buffers(tpl_tmp_buffers);
        return false_0 != 0;
    }
    return true_0 != 0;
}
pub const MIN_PYR_LEVEL: core::ffi::c_int = 1 as core::ffi::c_int;
#[inline]
unsafe extern "C-unwind" fn get_true_pyr_level(
    mut frame_level: core::ffi::c_int,
    mut frame_order: core::ffi::c_int,
    mut max_layer_depth: core::ffi::c_int,
) -> core::ffi::c_int {
    if frame_order == 0 as core::ffi::c_int {
        return MIN_PYR_LEVEL
    } else if frame_level == MAX_ARF_LAYERS {
        return max_layer_depth
    } else if frame_level == MAX_ARF_LAYERS + 1 as core::ffi::c_int {
        return MIN_PYR_LEVEL
    }
    return if 1 as core::ffi::c_int > frame_level {
        1 as core::ffi::c_int
    } else {
        frame_level
    };
}
#[inline]
unsafe extern "C-unwind" fn init_ref_map_pair(
    mut cpi: *mut AV1_COMP,
    mut ref_frame_map_pairs: *mut RefFrameMapPair,
) {
    if (*(*cpi).ppi).gf_group.update_type[(*cpi).gf_frame_index as usize]
        as core::ffi::c_int == KF_UPDATE as core::ffi::c_int
    {
        memset(
            ref_frame_map_pairs as *mut core::ffi::c_void,
            -(1 as core::ffi::c_int),
            (::core::mem::size_of::<RefFrameMapPair>() as size_t)
                .wrapping_mul(REF_FRAMES as core::ffi::c_int as size_t),
        );
        return;
    }
    memset(
        ref_frame_map_pairs as *mut core::ffi::c_void,
        0 as core::ffi::c_int,
        (::core::mem::size_of::<RefFrameMapPair>() as size_t)
            .wrapping_mul(REF_FRAMES as core::ffi::c_int as size_t),
    );
    let mut map_idx: core::ffi::c_int = 0 as core::ffi::c_int;
    while map_idx < REF_FRAMES as core::ffi::c_int {
        let buf: *const RefCntBuffer = (*cpi).common.ref_frame_map[map_idx as usize];
        if !((*ref_frame_map_pairs.offset(map_idx as isize)).disp_order
            == -(1 as core::ffi::c_int))
        {
            if buf.is_null() {
                (*ref_frame_map_pairs.offset(map_idx as isize)).disp_order = -(1
                    as core::ffi::c_int);
                (*ref_frame_map_pairs.offset(map_idx as isize)).pyr_level = -(1
                    as core::ffi::c_int);
            } else {
                if (*buf).ref_count > 1 as core::ffi::c_int {
                    let mut idx2: core::ffi::c_int = map_idx + 1 as core::ffi::c_int;
                    while idx2 < REF_FRAMES as core::ffi::c_int {
                        let buf2: *const RefCntBuffer = (*cpi)
                            .common
                            .ref_frame_map[idx2 as usize];
                        if buf2 == buf {
                            (*ref_frame_map_pairs.offset(idx2 as isize)).disp_order = -(1
                                as core::ffi::c_int);
                            (*ref_frame_map_pairs.offset(idx2 as isize)).pyr_level = -(1
                                as core::ffi::c_int);
                        }
                        idx2 += 1;
                    }
                }
                (*ref_frame_map_pairs.offset(map_idx as isize)).disp_order = (*buf)
                    .display_order_hint as core::ffi::c_int;
                (*ref_frame_map_pairs.offset(map_idx as isize)).pyr_level = (*buf)
                    .pyramid_level as core::ffi::c_int;
            }
        }
        map_idx += 1;
    }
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
unsafe extern "C-unwind" fn cond_cost_list(
    mut cpi: *const AV1_COMP,
    mut cost_list: *mut core::ffi::c_int,
) -> *mut core::ffi::c_int {
    let use_cost_list: core::ffi::c_int = ((*cpi).sf.mv_sf.subpel_search_method
        as core::ffi::c_int != SUBPEL_TREE as core::ffi::c_int
        && (*cpi).sf.mv_sf.use_fullpel_costlist != 0) as core::ffi::c_int;
    return if use_cost_list != 0 { cost_list } else { 0 as *mut core::ffi::c_int };
}
#[inline]
unsafe extern "C-unwind" fn get_mi_ext_idx(
    mi_row: core::ffi::c_int,
    mi_col: core::ffi::c_int,
    mi_alloc_bsize: BLOCK_SIZE,
    mbmi_ext_stride: core::ffi::c_int,
) -> core::ffi::c_int {
    let mi_ext_size_1d: core::ffi::c_int = mi_size_wide[mi_alloc_bsize as usize]
        as core::ffi::c_int;
    let mi_ext_row: core::ffi::c_int = mi_row / mi_ext_size_1d;
    let mi_ext_col: core::ffi::c_int = mi_col / mi_ext_size_1d;
    return mi_ext_row * mbmi_ext_stride + mi_ext_col;
}
#[inline]
unsafe extern "C-unwind" fn set_mode_info_offsets(
    mi_params: *const CommonModeInfoParams,
    mbmi_ext_info: *const MBMIExtFrameBufferInfo,
    x: *mut MACROBLOCK,
    xd: *mut MACROBLOCKD,
    mut mi_row: core::ffi::c_int,
    mut mi_col: core::ffi::c_int,
) {
    set_mi_offsets(mi_params, xd, mi_row, mi_col);
    let ext_idx: core::ffi::c_int = get_mi_ext_idx(
        mi_row,
        mi_col,
        (*mi_params).mi_alloc_bsize,
        (*mbmi_ext_info).stride,
    ) as core::ffi::c_int;
    (*x).mbmi_ext_frame = ((*mbmi_ext_info).frame_base).offset(ext_idx as isize);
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
static mut disable_order: [MV_REFERENCE_FRAME; 4] = [
    LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
    LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
    ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
    BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
];
static mut ref_frame_priority_order: [MV_REFERENCE_FRAME; 7] = [
    LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
    ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
    BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
    GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
    ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
    LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
    LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
];
#[inline]
unsafe extern "C-unwind" fn get_ref_frame_flags(
    sf: *const SPEED_FEATURES,
    use_one_pass_rt_params: core::ffi::c_int,
    mut ref_frames: *mut *const YV12_BUFFER_CONFIG,
    ext_ref_frame_flags: core::ffi::c_int,
) -> core::ffi::c_int {
    let mut flags: core::ffi::c_int = ext_ref_frame_flags;
    let mut i: core::ffi::c_int = 1 as core::ffi::c_int;
    while i < INTER_REFS_PER_FRAME as core::ffi::c_int {
        let this_ref: *const YV12_BUFFER_CONFIG = *ref_frames.offset(i as isize);
        let mut index: core::ffi::c_int = if use_one_pass_rt_params != 0
            && ref_frame_priority_order[i as usize] as core::ffi::c_int
                == GOLDEN_FRAME as core::ffi::c_int
        {
            1 as core::ffi::c_int + (*sf).rt_sf.use_nonrd_altref_frame
        } else {
            i
        };
        let mut j: core::ffi::c_int = 0 as core::ffi::c_int;
        while j < index {
            if this_ref == *ref_frames.offset(j as isize)
                && flags
                    & (1 as core::ffi::c_int)
                        << ref_frame_priority_order[j as usize] as core::ffi::c_int
                            - 1 as core::ffi::c_int != 0
            {
                flags
                    &= !((1 as core::ffi::c_int)
                        << ref_frame_priority_order[i as usize] as core::ffi::c_int
                            - 1 as core::ffi::c_int);
                break;
            } else {
                j += 1;
            }
        }
        i += 1;
    }
    return flags;
}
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
unsafe extern "C-unwind" fn is_frame_eligible_for_ref_pruning(
    mut gf_group: *const GF_GROUP,
    mut selective_ref_frame: core::ffi::c_int,
    mut prune_ref_frames: core::ffi::c_int,
    mut gf_index: core::ffi::c_int,
) -> core::ffi::c_int {
    return (selective_ref_frame > 0 as core::ffi::c_int
        && prune_ref_frames > 0 as core::ffi::c_int
        && is_frame_tpl_eligible(gf_group, gf_index as uint8_t) == 0)
        as core::ffi::c_int;
}
#[inline]
unsafe extern "C-unwind" fn av1_pixels_to_mi(mut pixels: core::ffi::c_int) -> core::ffi::c_int {
    return (pixels
        + (((1 as core::ffi::c_int) << 3 as core::ffi::c_int) - 1 as core::ffi::c_int)
        & !(((1 as core::ffi::c_int) << 3 as core::ffi::c_int) - 1 as core::ffi::c_int))
        >> MI_SIZE_LOG2;
}
#[inline]
unsafe extern "C-unwind" fn init_interp_filter_params(
    mut interp_filter_params: *mut *const InterpFilterParams,
    mut filter: *const InterpFilters,
    mut block_width: core::ffi::c_int,
    mut block_height: core::ffi::c_int,
    mut is_intrabc: core::ffi::c_int,
) {
    if is_intrabc as core::ffi::c_long != 0 {
        let fresh10 = &raw mut *interp_filter_params
            .offset(0 as core::ffi::c_int as isize);
        *fresh10 = &raw const av1_intrabc_filter_params;
        let fresh11 = &raw mut *interp_filter_params
            .offset(1 as core::ffi::c_int as isize);
        *fresh11 = &raw const av1_intrabc_filter_params;
    } else {
        let fresh12 = &raw mut *interp_filter_params
            .offset(0 as core::ffi::c_int as isize);
        *fresh12 = av1_get_interp_filter_params_with_block_size(
            (*filter).x_filter as InterpFilter,
            block_width,
        );
        let fresh13 = &raw mut *interp_filter_params
            .offset(1 as core::ffi::c_int as isize);
        *fresh13 = av1_get_interp_filter_params_with_block_size(
            (*filter).y_filter as InterpFilter,
            block_height,
        );
    };
}
#[inline]
unsafe extern "C-unwind" fn init_inter_block_params(
    mut inter_pred_params: *mut InterPredParams,
    mut block_width: core::ffi::c_int,
    mut block_height: core::ffi::c_int,
    mut pix_row: core::ffi::c_int,
    mut pix_col: core::ffi::c_int,
    mut subsampling_x: core::ffi::c_int,
    mut subsampling_y: core::ffi::c_int,
    mut bit_depth: core::ffi::c_int,
    mut use_hbd_buf: core::ffi::c_int,
    mut is_intrabc: core::ffi::c_int,
) {
    (*inter_pred_params).block_width = block_width;
    (*inter_pred_params).block_height = block_height;
    (*inter_pred_params).pix_row = pix_row;
    (*inter_pred_params).pix_col = pix_col;
    (*inter_pred_params).subsampling_x = subsampling_x;
    (*inter_pred_params).subsampling_y = subsampling_y;
    (*inter_pred_params).bit_depth = bit_depth;
    (*inter_pred_params).use_hbd_buf = use_hbd_buf;
    (*inter_pred_params).is_intrabc = is_intrabc;
    (*inter_pred_params).mode = TRANSLATION_PRED;
    (*inter_pred_params).comp_mode = UNIFORM_SINGLE;
    (*inter_pred_params).top = -((AOM_BORDER_IN_PIXELS >> subsampling_y)
        - AOM_INTERP_EXTEND << SCALE_SUBPEL_BITS);
    (*inter_pred_params).left = -((AOM_BORDER_IN_PIXELS >> subsampling_x)
        - AOM_INTERP_EXTEND << SCALE_SUBPEL_BITS);
}
#[inline]
unsafe extern "C-unwind" fn av1_init_inter_params(
    mut inter_pred_params: *mut InterPredParams,
    mut block_width: core::ffi::c_int,
    mut block_height: core::ffi::c_int,
    mut pix_row: core::ffi::c_int,
    mut pix_col: core::ffi::c_int,
    mut subsampling_x: core::ffi::c_int,
    mut subsampling_y: core::ffi::c_int,
    mut bit_depth: core::ffi::c_int,
    mut use_hbd_buf: core::ffi::c_int,
    mut is_intrabc: core::ffi::c_int,
    mut sf: *const scale_factors,
    mut ref_buf: *const buf_2d,
    mut interp_filters: int_interpfilters,
) {
    init_inter_block_params(
        inter_pred_params,
        block_width,
        block_height,
        pix_row,
        pix_col,
        subsampling_x,
        subsampling_y,
        bit_depth,
        use_hbd_buf,
        is_intrabc,
    );
    init_interp_filter_params(
        ((*inter_pred_params).interp_filter_params).as_mut_ptr(),
        &raw mut interp_filters.as_filters,
        block_width,
        block_height,
        is_intrabc,
    );
    (*inter_pred_params).scale_factors = sf;
    (*inter_pred_params).ref_frame_buf = *ref_buf;
}
#[inline]
unsafe extern "C-unwind" fn av1_init_comp_mode(mut inter_pred_params: *mut InterPredParams) {
    (*inter_pred_params).comp_mode = UNIFORM_COMP;
}
#[inline]
unsafe extern "C-unwind" fn coded_to_superres_mi(
    mut mi_col: core::ffi::c_int,
    mut denom: core::ffi::c_int,
) -> core::ffi::c_int {
    return (mi_col * denom + SCALE_NUMERATOR / 2 as core::ffi::c_int) / SCALE_NUMERATOR;
}
#[inline]
unsafe extern "C-unwind" fn av1_encoder_get_relative_dist(
    mut a: core::ffi::c_int,
    mut b: core::ffi::c_int,
) -> core::ffi::c_int {
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(a >= 0 as core::ffi::c_int && b >= 0 as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"a >= 0 && b >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt.h\0" as *const u8
                as *const core::ffi::c_char,
            174 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 30],
                [core::ffi::c_char; 30],
            >(*b"av1_encoder_get_relative_dist\0"))
                .as_ptr(),
        );
    } else {};
    return a - b;
}
#[inline]
unsafe extern "C-unwind" fn prune_ref(
    ref_frame: *const MV_REFERENCE_FRAME,
    ref_display_order_hint: *const core::ffi::c_uint,
    frame_display_order_hint: core::ffi::c_uint,
    mut ref_frame_list: *const core::ffi::c_int,
) -> core::ffi::c_int {
    let mut i: core::ffi::c_int = 0 as core::ffi::c_int;
    while i < 2 as core::ffi::c_int {
        if !(*ref_frame_list.offset(i as isize) == NONE_FRAME as core::ffi::c_int) {
            if *ref_frame.offset(0 as core::ffi::c_int as isize) as core::ffi::c_int
                == *ref_frame_list.offset(i as isize)
                || *ref_frame.offset(1 as core::ffi::c_int as isize) as core::ffi::c_int
                    == *ref_frame_list.offset(i as isize)
            {
                if av1_encoder_get_relative_dist(
                    *ref_display_order_hint
                        .offset(
                            (*ref_frame_list.offset(i as isize)
                                - LAST_FRAME as core::ffi::c_int) as isize,
                        ) as core::ffi::c_int,
                    frame_display_order_hint as core::ffi::c_int,
                ) < 0 as core::ffi::c_int
                {
                    return 1 as core::ffi::c_int;
                }
            }
        }
        i += 1;
    }
    return 0 as core::ffi::c_int;
}
#[inline]
unsafe extern "C-unwind" fn has_closest_ref_frames(
    mut ref_frame: *const MV_REFERENCE_FRAME,
    mut closest_past_ref: int8_t,
    mut closest_future_ref: int8_t,
) -> core::ffi::c_int {
    let mut has_closest_past_ref: core::ffi::c_int = (*ref_frame
        .offset(0 as core::ffi::c_int as isize) as core::ffi::c_int
        == closest_past_ref as core::ffi::c_int
        || *ref_frame.offset(1 as core::ffi::c_int as isize) as core::ffi::c_int
            == closest_past_ref as core::ffi::c_int) as core::ffi::c_int;
    let mut has_closest_future_ref: core::ffi::c_int = (*ref_frame
        .offset(0 as core::ffi::c_int as isize) as core::ffi::c_int
        == closest_future_ref as core::ffi::c_int
        || *ref_frame.offset(1 as core::ffi::c_int as isize) as core::ffi::c_int
            == closest_future_ref as core::ffi::c_int) as core::ffi::c_int;
    return (has_closest_past_ref != 0 && has_closest_future_ref != 0)
        as core::ffi::c_int;
}
#[inline]
unsafe extern "C-unwind" fn has_best_pred_mv_sad(
    mut ref_frame: *const MV_REFERENCE_FRAME,
    x: *const MACROBLOCK,
) -> core::ffi::c_int {
    let mut has_best_past_pred_mv_sad: core::ffi::c_int = 0 as core::ffi::c_int;
    let mut has_best_future_pred_mv_sad: core::ffi::c_int = 0 as core::ffi::c_int;
    if (*x).best_pred_mv_sad[0 as core::ffi::c_int as usize] < INT_MAX
        && (*x).best_pred_mv_sad[1 as core::ffi::c_int as usize] < INT_MAX
    {
        has_best_past_pred_mv_sad = ((*x)
            .pred_mv_sad[*ref_frame.offset(0 as core::ffi::c_int as isize) as usize]
            == (*x).best_pred_mv_sad[0 as core::ffi::c_int as usize]
            || (*x)
                .pred_mv_sad[*ref_frame.offset(1 as core::ffi::c_int as isize) as usize]
                == (*x).best_pred_mv_sad[0 as core::ffi::c_int as usize])
            as core::ffi::c_int;
        has_best_future_pred_mv_sad = ((*x)
            .pred_mv_sad[*ref_frame.offset(0 as core::ffi::c_int as isize) as usize]
            == (*x).best_pred_mv_sad[1 as core::ffi::c_int as usize]
            || (*x)
                .pred_mv_sad[*ref_frame.offset(1 as core::ffi::c_int as isize) as usize]
                == (*x).best_pred_mv_sad[1 as core::ffi::c_int as usize])
            as core::ffi::c_int;
    }
    return (has_best_past_pred_mv_sad != 0 && has_best_future_pred_mv_sad != 0)
        as core::ffi::c_int;
}
#[inline]
unsafe extern "C-unwind" fn prune_ref_by_selective_ref_frame(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    ref_frame: *const MV_REFERENCE_FRAME,
    ref_display_order_hint: *const core::ffi::c_uint,
) -> core::ffi::c_int {
    let sf: *const SPEED_FEATURES = &(*cpi).sf;
    if (*sf).inter_sf.selective_ref_frame == 0 {
        return 0 as core::ffi::c_int;
    }
    let comp_pred: core::ffi::c_int = (*ref_frame.offset(1 as core::ffi::c_int as isize)
        as core::ffi::c_int > INTRA_FRAME as core::ffi::c_int) as core::ffi::c_int;
    if (*sf).inter_sf.selective_ref_frame >= 2 as core::ffi::c_int
        || (*sf).inter_sf.selective_ref_frame == 1 as core::ffi::c_int && comp_pred != 0
    {
        let mut ref_frame_list: [core::ffi::c_int; 2] = [
            LAST3_FRAME as core::ffi::c_int,
            LAST2_FRAME as core::ffi::c_int,
        ];
        if !x.is_null() {
            if (*x).tpl_keep_ref_frame[LAST3_FRAME as core::ffi::c_int as usize]
                as core::ffi::c_int != 0
                || (*x).pred_mv_sad[LAST3_FRAME as core::ffi::c_int as usize]
                    == (*x).best_pred_mv_sad[0 as core::ffi::c_int as usize]
            {
                ref_frame_list[0 as core::ffi::c_int as usize] = NONE_FRAME
                    as core::ffi::c_int;
            }
            if (*x).tpl_keep_ref_frame[LAST2_FRAME as core::ffi::c_int as usize]
                as core::ffi::c_int != 0
                || (*x).pred_mv_sad[LAST2_FRAME as core::ffi::c_int as usize]
                    == (*x).best_pred_mv_sad[0 as core::ffi::c_int as usize]
            {
                ref_frame_list[1 as core::ffi::c_int as usize] = NONE_FRAME
                    as core::ffi::c_int;
            }
        }
        if prune_ref(
            ref_frame,
            ref_display_order_hint,
            *ref_display_order_hint
                .offset(
                    (GOLDEN_FRAME as core::ffi::c_int - LAST_FRAME as core::ffi::c_int)
                        as isize,
                ),
            ref_frame_list.as_mut_ptr(),
        ) != 0
        {
            return 1 as core::ffi::c_int;
        }
    }
    if (*sf).inter_sf.selective_ref_frame >= 3 as core::ffi::c_int {
        let mut ref_frame_list_0: [core::ffi::c_int; 2] = [
            ALTREF2_FRAME as core::ffi::c_int,
            BWDREF_FRAME as core::ffi::c_int,
        ];
        if !x.is_null() {
            if (*x).tpl_keep_ref_frame[ALTREF2_FRAME as core::ffi::c_int as usize]
                as core::ffi::c_int != 0
                || (*x).pred_mv_sad[ALTREF2_FRAME as core::ffi::c_int as usize]
                    == (*x).best_pred_mv_sad[0 as core::ffi::c_int as usize]
            {
                ref_frame_list_0[0 as core::ffi::c_int as usize] = NONE_FRAME
                    as core::ffi::c_int;
            }
            if (*x).tpl_keep_ref_frame[BWDREF_FRAME as core::ffi::c_int as usize]
                as core::ffi::c_int != 0
                || (*x).pred_mv_sad[BWDREF_FRAME as core::ffi::c_int as usize]
                    == (*x).best_pred_mv_sad[0 as core::ffi::c_int as usize]
            {
                ref_frame_list_0[1 as core::ffi::c_int as usize] = NONE_FRAME
                    as core::ffi::c_int;
            }
        }
        if prune_ref(
            ref_frame,
            ref_display_order_hint,
            *ref_display_order_hint
                .offset(
                    (LAST_FRAME as core::ffi::c_int - LAST_FRAME as core::ffi::c_int)
                        as isize,
                ),
            ref_frame_list_0.as_mut_ptr(),
        ) != 0
        {
            return 1 as core::ffi::c_int;
        }
    }
    if !x.is_null() && (*sf).inter_sf.prune_comp_ref_frames != 0 && comp_pred != 0 {
        let mut closest_ref_frames: core::ffi::c_int = has_closest_ref_frames(
            ref_frame,
            (*cpi).ref_frame_dist_info.nearest_past_ref,
            (*cpi).ref_frame_dist_info.nearest_future_ref,
        );
        let ref_idx0: core::ffi::c_int = *ref_frame
            .offset(0 as core::ffi::c_int as isize) as core::ffi::c_int
            - LAST_FRAME as core::ffi::c_int as core::ffi::c_int;
        let ref_idx1: core::ffi::c_int = *ref_frame
            .offset(1 as core::ffi::c_int as isize) as core::ffi::c_int
            - LAST_FRAME as core::ffi::c_int as core::ffi::c_int;
        let keep_comp_ref_pair_mask: core::ffi::c_int = ((*cpi).keep_comp_ref_frame_mask
            & (1 as core::ffi::c_int) << ref_idx0 != 0
            && (*cpi).keep_comp_ref_frame_mask & (1 as core::ffi::c_int) << ref_idx1
                != 0) as core::ffi::c_int;
        if !(keep_comp_ref_pair_mask != 0 || closest_ref_frames != 0) {
            if (*sf).inter_sf.prune_comp_ref_frames >= 3 as core::ffi::c_int {
                return 1 as core::ffi::c_int
            } else if (*sf).inter_sf.prune_comp_ref_frames >= 1 as core::ffi::c_int {
                if has_best_pred_mv_sad(ref_frame, x) == 0 as core::ffi::c_int {
                    return 1 as core::ffi::c_int;
                }
            }
        }
    }
    return 0 as core::ffi::c_int;
}
#[inline]
unsafe extern "C-unwind" fn read_one_frame_stats(
    mut p: *const TWO_PASS,
    mut frm: core::ffi::c_int,
) -> *const FIRSTPASS_STATS {
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(frm >= 0 as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"frm >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe_utils.h\0" as *const u8
                as *const core::ffi::c_char,
            331 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 21],
                [core::ffi::c_char; 21],
            >(*b"read_one_frame_stats\0"))
                .as_ptr(),
        );
    } else {};
    if frm < 0 as core::ffi::c_int
        || ((*(*p).stats_buf_ctx).stats_in_start).offset(frm as isize)
            > (*(*p).stats_buf_ctx).stats_in_end
    {
        return 0 as *const FIRSTPASS_STATS;
    }
    return &raw mut *((*(*p).stats_buf_ctx).stats_in_start).offset(frm as isize)
        as *mut FIRSTPASS_STATS;
}
#[inline]
unsafe extern "C-unwind" fn get_num_refs_to_disable(
    mut cpi: *const AV1_COMP,
    mut ref_frame_flags: *const core::ffi::c_int,
    mut ref_display_order_hint: *const core::ffi::c_uint,
    mut cur_frame_display_index: core::ffi::c_uint,
) -> core::ffi::c_uint {
    let mut num_refs_to_disable: core::ffi::c_uint = 0 as core::ffi::c_uint;
    if (*cpi).sf.inter_sf.selective_ref_frame >= 3 as core::ffi::c_int {
        num_refs_to_disable = num_refs_to_disable.wrapping_add(1);
        if (*cpi).sf.inter_sf.selective_ref_frame >= 6 as core::ffi::c_int {
            num_refs_to_disable = num_refs_to_disable
                .wrapping_add(2 as core::ffi::c_uint);
        } else if (*cpi).sf.inter_sf.selective_ref_frame == 5 as core::ffi::c_int
            && *ref_frame_flags
                & av1_ref_frame_flag_list[LAST2_FRAME as core::ffi::c_int as usize]
                    as core::ffi::c_int != 0
        {
            let last2_frame_dist: core::ffi::c_int = av1_encoder_get_relative_dist(
                *ref_display_order_hint
                    .offset(
                        (LAST2_FRAME as core::ffi::c_int
                            - LAST_FRAME as core::ffi::c_int) as isize,
                    ) as core::ffi::c_int,
                cur_frame_display_index as core::ffi::c_int,
            ) as core::ffi::c_int;
            if abs(last2_frame_dist) > 2 as core::ffi::c_int {
                num_refs_to_disable = num_refs_to_disable.wrapping_add(1);
            } else if is_stat_consumption_stage_twopass(cpi) != 0 {
                let this_frame_stats: *const FIRSTPASS_STATS = read_one_frame_stats(
                    &raw mut (*(*cpi).ppi).twopass,
                    cur_frame_display_index as core::ffi::c_int,
                ) as *const FIRSTPASS_STATS;
                let coded_error_per_mb: core::ffi::c_double = (*this_frame_stats)
                    .coded_error;
                if coded_error_per_mb < 100.0f64 {
                    num_refs_to_disable = num_refs_to_disable.wrapping_add(1);
                }
            }
        }
    }
    return num_refs_to_disable;
}
#[inline]
unsafe extern "C-unwind" fn get_max_allowed_ref_frames(
    mut cpi: *const AV1_COMP,
    mut ref_frame_flags: *const core::ffi::c_int,
    mut ref_display_order_hint: *const core::ffi::c_uint,
    mut cur_frame_display_index: core::ffi::c_uint,
) -> core::ffi::c_int {
    let max_reference_frames: core::ffi::c_uint = (*cpi)
        .oxcf
        .ref_frm_cfg
        .max_reference_frames;
    let num_refs_to_disable: core::ffi::c_uint = get_num_refs_to_disable(
        cpi,
        ref_frame_flags,
        ref_display_order_hint,
        cur_frame_display_index,
    ) as core::ffi::c_uint;
    let max_allowed_refs_for_given_speed: core::ffi::c_uint = (INTER_REFS_PER_FRAME
        as core::ffi::c_int as core::ffi::c_uint)
        .wrapping_sub(num_refs_to_disable);
    return (if max_allowed_refs_for_given_speed < max_reference_frames {
        max_allowed_refs_for_given_speed
    } else {
        max_reference_frames
    }) as core::ffi::c_int;
}
#[inline]
unsafe extern "C-unwind" fn enforce_max_ref_frames(
    mut cpi: *mut AV1_COMP,
    mut ref_frame_flags: *mut core::ffi::c_int,
    mut ref_display_order_hint: *const core::ffi::c_uint,
    mut cur_frame_display_index: core::ffi::c_uint,
) {
    let mut ref_frame: MV_REFERENCE_FRAME = 0;
    let mut total_valid_refs: core::ffi::c_int = 0 as core::ffi::c_int;
    ref_frame = LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME;
    while ref_frame as core::ffi::c_int <= ALTREF_FRAME as core::ffi::c_int {
        if *ref_frame_flags
            & av1_ref_frame_flag_list[ref_frame as usize] as core::ffi::c_int != 0
        {
            total_valid_refs += 1;
        }
        ref_frame += 1;
    }
    let max_allowed_refs: core::ffi::c_int = get_max_allowed_ref_frames(
        cpi,
        ref_frame_flags,
        ref_display_order_hint,
        cur_frame_display_index,
    ) as core::ffi::c_int;
    let mut i: core::ffi::c_int = 0 as core::ffi::c_int;
    while i < 4 as core::ffi::c_int && total_valid_refs > max_allowed_refs {
        let ref_frame_to_disable: MV_REFERENCE_FRAME = disable_order[i as usize];
        if !(*ref_frame_flags
            & av1_ref_frame_flag_list[ref_frame_to_disable as usize] as core::ffi::c_int
            == 0)
        {
            match ref_frame_to_disable as core::ffi::c_int {
                3 => {
                    *ref_frame_flags &= !(AOM_LAST3_FLAG as core::ffi::c_int);
                }
                2 => {
                    *ref_frame_flags &= !(AOM_LAST2_FLAG as core::ffi::c_int);
                }
                6 => {
                    *ref_frame_flags &= !(AOM_ALT2_FLAG as core::ffi::c_int);
                }
                5 => {
                    *ref_frame_flags &= !(AOM_GOLD_FLAG as core::ffi::c_int);
                }
                _ => {
                    if cfg!(debug_assertions) as core::ffi::c_int != 0
                        && 0 as core::ffi::c_int == 0
                    {
                        crate::platform::ferrisma_assert_fail(
                            b"0\0" as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/encodeframe_utils.h\0"
                                as *const u8 as *const core::ffi::c_char,
                            578 as core::ffi::c_uint,
                            (::core::mem::transmute::<
                                [u8; 23],
                                [core::ffi::c_char; 23],
                            >(*b"enforce_max_ref_frames\0"))
                                .as_ptr(),
                        );
                    } else {};
                }
            }
            total_valid_refs -= 1;
        }
        i += 1;
    }
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(total_valid_refs <= max_allowed_refs)
    {
        crate::platform::ferrisma_assert_fail(
            b"total_valid_refs <= max_allowed_refs\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe_utils.h\0" as *const u8
                as *const core::ffi::c_char,
            582 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 23],
                [core::ffi::c_char; 23],
            >(*b"enforce_max_ref_frames\0"))
                .as_ptr(),
        );
    } else {};
}
pub const NUM_JOINT_ME_REFINE_ITER: core::ffi::c_int = 2 as core::ffi::c_int;
#[inline]
unsafe extern "C-unwind" fn exp_bounded(mut v: core::ffi::c_double) -> core::ffi::c_double {
    if v > 700 as core::ffi::c_int as core::ffi::c_double {
        return DBL_MAX
    } else if v < -(700 as core::ffi::c_int) as core::ffi::c_double {
        return 0 as core::ffi::c_int as core::ffi::c_double
    }
    return exp(v);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_init_tpl_txfm_stats")]
pub unsafe extern "C-unwind" fn av1_init_tpl_txfm_stats(mut tpl_txfm_stats: *mut TplTxfmStats) {
    (*tpl_txfm_stats).ready = 0 as core::ffi::c_int;
    (*tpl_txfm_stats).coeff_num = 256 as core::ffi::c_int;
    (*tpl_txfm_stats).txfm_block_count = 0 as core::ffi::c_int;
    memset(
        ((*tpl_txfm_stats).abs_coeff_sum).as_mut_ptr() as *mut core::ffi::c_void,
        0 as core::ffi::c_int,
        (::core::mem::size_of::<core::ffi::c_double>() as size_t)
            .wrapping_mul((*tpl_txfm_stats).coeff_num as size_t),
    );
    memset(
        ((*tpl_txfm_stats).abs_coeff_mean).as_mut_ptr() as *mut core::ffi::c_void,
        0 as core::ffi::c_int,
        (::core::mem::size_of::<core::ffi::c_double>() as size_t)
            .wrapping_mul((*tpl_txfm_stats).coeff_num as size_t),
    );
}
#[inline]
unsafe extern "C-unwind" fn get_quantize_error(
    mut x: *const MACROBLOCK,
    mut plane: core::ffi::c_int,
    mut coeff: *const tran_low_t,
    mut qcoeff: *mut tran_low_t,
    mut dqcoeff: *mut tran_low_t,
    mut tx_size: TX_SIZE,
    mut eob: *mut uint16_t,
    mut recon_error: *mut int64_t,
    mut sse: *mut int64_t,
) {
    let p: *const macroblock_plane = &*((*x).plane).as_ptr().offset(plane as isize)
        as *const macroblock_plane;
    let mut xd: *const MACROBLOCKD = &(*x).e_mbd;
    let scan_order: *const SCAN_ORDER = &*(*av1_scan_orders
        .as_ptr()
        .offset(tx_size as isize))
        .as_ptr()
        .offset(DCT_DCT as core::ffi::c_int as isize) as *const SCAN_ORDER;
    let mut pix_num: core::ffi::c_int = (1 as core::ffi::c_int)
        << num_pels_log2_lookup[txsize_to_bsize[tx_size as usize] as usize]
            as core::ffi::c_int;
    let shift: core::ffi::c_int = if tx_size as core::ffi::c_int
        == TX_32X32 as core::ffi::c_int
    {
        0 as core::ffi::c_int
    } else {
        2 as core::ffi::c_int
    };
    let mut quant_param: QUANT_PARAM = QUANT_PARAM {
        log_scale: 0,
        tx_size: 0,
        qmatrix: 0 as *const qm_val_t,
        iqmatrix: 0 as *const qm_val_t,
        use_quant_b_adapt: 0,
        use_optimize_b: 0,
        xform_quant_idx: 0,
    };
    av1_setup_quant(
        tx_size,
        0 as core::ffi::c_int,
        AV1_XFORM_QUANT_FP as core::ffi::c_int,
        0 as core::ffi::c_int,
        &raw mut quant_param,
    );
    if is_cur_buf_hbd(xd) != 0 {
        av1_highbd_quantize_fp_facade(
            coeff,
            pix_num as intptr_t,
            p as *const MACROBLOCK_PLANE,
            qcoeff,
            dqcoeff,
            eob,
            scan_order,
            &raw mut quant_param,
        );
        *recon_error = av1_highbd_block_error
            .expect(
                "non-null function pointer",
            )(coeff, dqcoeff, pix_num as intptr_t, sse, (*xd).bd) >> shift;
    } else {
        av1_quantize_fp_facade(
            coeff,
            pix_num as intptr_t,
            p as *const MACROBLOCK_PLANE,
            qcoeff,
            dqcoeff,
            eob,
            scan_order,
            &raw mut quant_param,
        );
        *recon_error = av1_block_error
            .expect(
                "non-null function pointer",
            )(coeff, dqcoeff, pix_num as intptr_t, sse) >> shift;
    }
    *recon_error = if *recon_error > 1 as int64_t { *recon_error } else { 1 as int64_t };
    *sse = *sse >> shift;
    *sse = if *sse > 1 as int64_t { *sse } else { 1 as int64_t };
}
#[inline]
unsafe extern "C-unwind" fn set_tpl_stats_block_size(
    mut block_mis_log2: *mut uint8_t,
    mut tpl_bsize_1d: *mut uint8_t,
) {
    *block_mis_log2 = 2 as uint8_t;
    *tpl_bsize_1d = 16 as uint8_t;
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(*tpl_bsize_1d as core::ffi::c_int >= 16 as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"*tpl_bsize_1d >= 16\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                as *const core::ffi::c_char,
            149 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 25],
                [core::ffi::c_char; 25],
            >(*b"set_tpl_stats_block_size\0"))
                .as_ptr(),
        );
    } else {};
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_setup_tpl_buffers")]
pub unsafe extern "C-unwind" fn av1_setup_tpl_buffers(
    ppi: *mut AV1_PRIMARY,
    mi_params: *mut CommonModeInfoParams,
    mut width: core::ffi::c_int,
    mut height: core::ffi::c_int,
    mut byte_alignment: core::ffi::c_int,
    mut lag_in_frames: core::ffi::c_int,
) {
    let seq_params: *mut SequenceHeader = &raw mut (*ppi).seq_params;
    let tpl_data: *mut TplParams = &raw mut (*ppi).tpl_data;
    set_tpl_stats_block_size(
        &raw mut (*tpl_data).tpl_stats_block_mis_log2,
        &raw mut (*tpl_data).tpl_bsize_1d,
    );
    let block_mis_log2: uint8_t = (*tpl_data).tpl_stats_block_mis_log2;
    (*tpl_data).border_in_pixels = (*tpl_data).tpl_bsize_1d as core::ffi::c_int
        + 2 as core::ffi::c_int * 4 as core::ffi::c_int
        + (((1 as core::ffi::c_int) << 5 as core::ffi::c_int) - 1 as core::ffi::c_int)
        & !(((1 as core::ffi::c_int) << 5 as core::ffi::c_int) - 1 as core::ffi::c_int);
    let alloc_y_plane_only: core::ffi::c_int = if (*(*ppi).cpi)
        .sf
        .tpl_sf
        .use_y_only_rate_distortion != 0
    {
        1 as core::ffi::c_int
    } else {
        0 as core::ffi::c_int
    };
    let mut frame: core::ffi::c_int = 0 as core::ffi::c_int;
    while frame
        < MAX_TPL_FRAME_IDX + REF_FRAMES as core::ffi::c_int + 1 as core::ffi::c_int
    {
        let mi_cols: core::ffi::c_int = (*mi_params).mi_cols
            + (((1 as core::ffi::c_int) << 7 as core::ffi::c_int - 2 as core::ffi::c_int)
                - 1 as core::ffi::c_int)
            & !(((1 as core::ffi::c_int)
                << 7 as core::ffi::c_int - 2 as core::ffi::c_int)
                - 1 as core::ffi::c_int);
        let mi_rows: core::ffi::c_int = (*mi_params).mi_rows
            + (((1 as core::ffi::c_int) << 7 as core::ffi::c_int - 2 as core::ffi::c_int)
                - 1 as core::ffi::c_int)
            & !(((1 as core::ffi::c_int)
                << 7 as core::ffi::c_int - 2 as core::ffi::c_int)
                - 1 as core::ffi::c_int);
        let mut tpl_frame: *mut TplDepFrame = &raw mut *((*tpl_data).tpl_stats_buffer)
            .as_mut_ptr()
            .offset(frame as isize) as *mut TplDepFrame;
        (*tpl_frame).is_valid = 0 as uint8_t;
        (*tpl_frame).width = mi_cols >> block_mis_log2 as core::ffi::c_int;
        (*tpl_frame).height = mi_rows >> block_mis_log2 as core::ffi::c_int;
        (*tpl_frame).stride = (*tpl_data).tpl_stats_buffer[frame as usize].width;
        (*tpl_frame).mi_rows = (*mi_params).mi_rows;
        (*tpl_frame).mi_cols = (*mi_params).mi_cols;
        frame += 1;
    }
    (*tpl_data).tpl_frame = &raw mut *((*tpl_data).tpl_stats_buffer)
        .as_mut_ptr()
        .offset((REF_FRAMES as core::ffi::c_int + 1 as core::ffi::c_int) as isize)
        as *mut TplDepFrame;
    if lag_in_frames <= 1 as core::ffi::c_int {
        return;
    }
    if cfg!(debug_assertions) as core::ffi::c_int != 0 && (*ppi).error.setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"(&ppi->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                as *const core::ffi::c_char,
            186 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 22],
                [core::ffi::c_char; 22],
            >(*b"av1_setup_tpl_buffers\0"))
                .as_ptr(),
        );
    } else {};
    (*tpl_data).txfm_stats_list = aom_calloc(
        (2 as core::ffi::c_int * 48 as core::ffi::c_int + REF_FRAMES as core::ffi::c_int
            + 1 as core::ffi::c_int) as size_t,
        ::core::mem::size_of::<TplTxfmStats>() as size_t,
    ) as *mut TplTxfmStats;
    if ((*tpl_data).txfm_stats_list).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                &raw mut (*ppi).error as *mut aom_internal_error_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate tpl_data->txfm_stats_list at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                    as *const core::ffi::c_char,
                186 as core::ffi::c_int,
            );
        } else {
            aom_internal_error(
                &raw mut (*ppi).error as *mut aom_internal_error_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate tpl_data->txfm_stats_list\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    let mut frame_0: core::ffi::c_int = 0 as core::ffi::c_int;
    while frame_0 < lag_in_frames {
        if cfg!(debug_assertions) as core::ffi::c_int != 0
            && (*ppi).error.setjmp == 0
        {
            crate::platform::ferrisma_assert_fail(
                b"(&ppi->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                    as *const core::ffi::c_char,
                193 as core::ffi::c_uint,
                (::core::mem::transmute::<
                    [u8; 22],
                    [core::ffi::c_char; 22],
                >(*b"av1_setup_tpl_buffers\0"))
                    .as_ptr(),
            );
        } else {};
        (*tpl_data).tpl_stats_pool[frame_0 as usize] = aom_calloc(
            ((*tpl_data).tpl_stats_buffer[frame_0 as usize].width
                * (*tpl_data).tpl_stats_buffer[frame_0 as usize].height) as size_t,
            ::core::mem::size_of::<TplDepStats>() as size_t,
        ) as *mut TplDepStats;
        if ((*tpl_data).tpl_stats_pool[frame_0 as usize]).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    &raw mut (*ppi).error as *mut aom_internal_error_info,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate tpl_data->tpl_stats_pool[frame] at %s:%d\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                        as *const core::ffi::c_char,
                    193 as core::ffi::c_int,
                );
            } else {
                aom_internal_error(
                    &raw mut (*ppi).error as *mut aom_internal_error_info,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate tpl_data->tpl_stats_pool[frame]\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        if aom_alloc_frame_buffer(
            &raw mut *((*tpl_data).tpl_rec_pool).as_mut_ptr().offset(frame_0 as isize),
            width,
            height,
            (*seq_params).subsampling_x,
            (*seq_params).subsampling_y,
            (*seq_params).use_highbitdepth as core::ffi::c_int,
            (*tpl_data).border_in_pixels,
            byte_alignment,
            false_0 != 0,
            alloc_y_plane_only,
        ) != 0
        {
            aom_internal_error(
                &raw mut (*ppi).error as *mut aom_internal_error_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate frame buffer\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
        frame_0 += 1;
    }
    if aom_alloc_frame_buffer(
        &raw mut (*tpl_data).prev_gop_arf_src,
        width,
        height,
        (*seq_params).subsampling_x,
        (*seq_params).subsampling_y,
        (*seq_params).use_highbitdepth as core::ffi::c_int,
        (*tpl_data).border_in_pixels,
        byte_alignment,
        false_0 != 0,
        alloc_y_plane_only,
    ) != 0
    {
        aom_internal_error(
            &raw mut (*ppi).error as *mut aom_internal_error_info,
            AOM_CODEC_MEM_ERROR,
            b"Failed to allocate prev gop arf buffer\0" as *const u8
                as *const core::ffi::c_char,
        );
    }
    (*tpl_data).prev_gop_arf_disp_order = -(1 as core::ffi::c_int) as int64_t;
}
#[inline]
unsafe extern "C-unwind" fn tpl_subtract_block(
    mut bd_info: BitDepthInfo,
    mut rows: core::ffi::c_int,
    mut cols: core::ffi::c_int,
    mut diff: *mut int16_t,
    mut diff_stride: ptrdiff_t,
    mut src8: *const uint8_t,
    mut src_stride: ptrdiff_t,
    mut pred8: *const uint8_t,
    mut pred_stride: ptrdiff_t,
) {
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(rows >= 4 as core::ffi::c_int && cols >= 4 as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"rows >= 4 && cols >= 4\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                as *const core::ffi::c_char,
            220 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 19],
                [core::ffi::c_char; 19],
            >(*b"tpl_subtract_block\0"))
                .as_ptr(),
        );
    } else {};
    if bd_info.use_highbitdepth_buf != 0 {
        aom_highbd_subtract_block
            .expect(
                "non-null function pointer",
            )(rows, cols, diff, diff_stride, src8, src_stride, pred8, pred_stride);
        return;
    }
    aom_subtract_block
        .expect(
            "non-null function pointer",
        )(rows, cols, diff, diff_stride, src8, src_stride, pred8, pred_stride);
}
#[inline]
unsafe extern "C-unwind" fn tpl_get_satd_cost(
    mut bd_info: BitDepthInfo,
    mut src_diff: *mut int16_t,
    mut diff_stride: core::ffi::c_int,
    mut src: *const uint8_t,
    mut src_stride: core::ffi::c_int,
    mut dst: *const uint8_t,
    mut dst_stride: core::ffi::c_int,
    mut coeff: *mut tran_low_t,
    mut bw: core::ffi::c_int,
    mut bh: core::ffi::c_int,
    mut tx_size: TX_SIZE,
) -> int32_t {
    let pix_num: core::ffi::c_int = bw * bh;
    tpl_subtract_block(
        bd_info,
        bh,
        bw,
        src_diff,
        diff_stride as ptrdiff_t,
        src,
        src_stride as ptrdiff_t,
        dst,
        dst_stride as ptrdiff_t,
    );
    av1_quick_txfm(0 as core::ffi::c_int, tx_size, bd_info, src_diff, bw, coeff);
    return aom_satd_c(coeff, pix_num) as int32_t;
}
unsafe extern "C-unwind" fn rate_estimator(
    mut qcoeff: *const tran_low_t,
    mut eob: core::ffi::c_int,
    mut tx_size: TX_SIZE,
) -> core::ffi::c_int {
    let scan_order: *const SCAN_ORDER = &*(*av1_scan_orders
        .as_ptr()
        .offset(tx_size as isize))
        .as_ptr()
        .offset(DCT_DCT as core::ffi::c_int as isize) as *const SCAN_ORDER;
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !((1 as core::ffi::c_int)
            << num_pels_log2_lookup[txsize_to_bsize[tx_size as usize] as usize]
                as core::ffi::c_int >= eob)
    {
        crate::platform::ferrisma_assert_fail(
            b"(1 << num_pels_log2_lookup[txsize_to_bsize[tx_size]]) >= eob\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                as *const core::ffi::c_char,
            249 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 15],
                [core::ffi::c_char; 15],
            >(*b"rate_estimator\0"))
                .as_ptr(),
        );
    } else {};
    let mut rate_cost: core::ffi::c_int = 1 as core::ffi::c_int;
    let mut idx: core::ffi::c_int = 0 as core::ffi::c_int;
    while idx < eob {
        let mut abs_level: core::ffi::c_uint = abs(
            *qcoeff.offset(*((*scan_order).scan).offset(idx as isize) as isize),
        ) as core::ffi::c_uint;
        rate_cost
            += get_msb(abs_level.wrapping_add(1 as core::ffi::c_uint))
                + 1 as core::ffi::c_int
                + (abs_level > 0 as core::ffi::c_uint) as core::ffi::c_int;
        idx += 1;
    }
    return rate_cost << AV1_PROB_COST_SHIFT;
}
#[inline]
unsafe extern "C-unwind" fn txfm_quant_rdcost(
    mut x: *const MACROBLOCK,
    mut src_diff: *mut int16_t,
    mut diff_stride: core::ffi::c_int,
    mut src: *mut uint8_t,
    mut src_stride: core::ffi::c_int,
    mut dst: *mut uint8_t,
    mut dst_stride: core::ffi::c_int,
    mut coeff: *mut tran_low_t,
    mut qcoeff: *mut tran_low_t,
    mut dqcoeff: *mut tran_low_t,
    mut bw: core::ffi::c_int,
    mut bh: core::ffi::c_int,
    mut tx_size: TX_SIZE,
    mut do_recon: core::ffi::c_int,
    mut rate_cost: *mut core::ffi::c_int,
    mut recon_error: *mut int64_t,
    mut sse: *mut int64_t,
) {
    let mut xd: *const MACROBLOCKD = &(*x).e_mbd;
    let bd_info: BitDepthInfo = get_bit_depth_info(xd) as BitDepthInfo;
    let mut eob: uint16_t = 0;
    tpl_subtract_block(
        bd_info,
        bh,
        bw,
        src_diff,
        diff_stride as ptrdiff_t,
        src,
        src_stride as ptrdiff_t,
        dst,
        dst_stride as ptrdiff_t,
    );
    av1_quick_txfm(0 as core::ffi::c_int, tx_size, bd_info, src_diff, bw, coeff);
    get_quantize_error(
        x,
        0 as core::ffi::c_int,
        coeff,
        qcoeff,
        dqcoeff,
        tx_size,
        &raw mut eob,
        recon_error,
        sse,
    );
    *rate_cost = rate_estimator(qcoeff, eob as core::ffi::c_int, tx_size);
    if do_recon != 0 {
        av1_inverse_transform_block(
            xd,
            dqcoeff,
            0 as core::ffi::c_int,
            DCT_DCT as core::ffi::c_int as TX_TYPE,
            tx_size,
            dst,
            dst_stride,
            eob as core::ffi::c_int,
            0 as core::ffi::c_int,
        );
    }
}
unsafe extern "C-unwind" fn motion_estimation(
    mut cpi: *mut AV1_COMP,
    mut x: *mut MACROBLOCK,
    mut cur_frame_buf: *mut uint8_t,
    mut ref_frame_buf: *mut uint8_t,
    mut stride: core::ffi::c_int,
    mut ref_stride: core::ffi::c_int,
    mut width: core::ffi::c_int,
    mut ref_width: core::ffi::c_int,
    mut bsize: BLOCK_SIZE,
    mut center_mv: MV,
    mut best_mv: *mut int_mv,
) -> uint32_t {
    let mut cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mut tpl_sf: *mut TPL_SPEED_FEATURES = &raw mut (*cpi).sf.tpl_sf;
    let mut step_param: core::ffi::c_int = 0;
    let mut bestsme: uint32_t = UINT_MAX as uint32_t;
    let mut best_mv_stats: FULLPEL_MV_STATS = FULLPEL_MV_STATS {
        err_cost: 0,
        distortion: 0,
        sse: 0,
    };
    let mut distortion: core::ffi::c_int = 0;
    let mut sse: uint32_t = 0;
    let mut cost_list: [core::ffi::c_int; 5] = [0; 5];
    let mut start_mv: FULLPEL_MV = get_fullmv_from_mv(&raw mut center_mv);
    (*x).plane[0 as core::ffi::c_int as usize].src.buf = cur_frame_buf;
    (*x).plane[0 as core::ffi::c_int as usize].src.stride = stride;
    (*x).plane[0 as core::ffi::c_int as usize].src.width = width;
    (*xd)
        .plane[0 as core::ffi::c_int as usize]
        .pre[0 as core::ffi::c_int as usize]
        .buf = ref_frame_buf;
    (*xd)
        .plane[0 as core::ffi::c_int as usize]
        .pre[0 as core::ffi::c_int as usize]
        .stride = ref_stride;
    (*xd)
        .plane[0 as core::ffi::c_int as usize]
        .pre[0 as core::ffi::c_int as usize]
        .width = ref_width;
    step_param = (*tpl_sf).reduce_first_step_size;
    step_param = if step_param < 11 as core::ffi::c_int - 2 as core::ffi::c_int {
        step_param
    } else {
        11 as core::ffi::c_int - 2 as core::ffi::c_int
    };
    let mut search_site_cfg: *const search_site_config = ((*cpi)
        .mv_search_params
        .search_site_cfg[SS_CFG_SRC as core::ffi::c_int as usize])
        .as_mut_ptr();
    if (*search_site_cfg).stride != ref_stride {
        search_site_cfg = ((*cpi)
            .mv_search_params
            .search_site_cfg[SS_CFG_LOOKAHEAD as core::ffi::c_int as usize])
            .as_mut_ptr();
    }
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !((*search_site_cfg).stride == ref_stride)
    {
        crate::platform::ferrisma_assert_fail(
            b"search_site_cfg->stride == ref_stride\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                as *const core::ffi::c_char,
            314 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 18],
                [core::ffi::c_char; 18],
            >(*b"motion_estimation\0"))
                .as_ptr(),
        );
    } else {};
    let mut full_ms_params: FULLPEL_MOTION_SEARCH_PARAMS = FULLPEL_MOTION_SEARCH_PARAMS {
        bsize: BLOCK_4X4,
        vfp: 0 as *const aom_variance_fn_ptr_t,
        ms_buffers: MSBuffers {
            ref_0: 0 as *const buf_2d,
            src: 0 as *const buf_2d,
            second_pred: 0 as *const uint8_t,
            mask: 0 as *const uint8_t,
            mask_stride: 0,
            inv_mask: 0,
            wsrc: 0 as *const int32_t,
            obmc_mask: 0 as *const int32_t,
        },
        search_method: 0,
        search_sites: 0 as *const search_site_config,
        mv_limits: FullMvLimits {
            col_min: 0,
            col_max: 0,
            row_min: 0,
            row_max: 0,
        },
        run_mesh_search: 0,
        prune_mesh_search: 0,
        mesh_search_mv_diff_threshold: 0,
        force_mesh_thresh: 0,
        mesh_patterns: [0 as *const MESH_PATTERN; 2],
        fine_search_interval: 0,
        is_intra_mode: 0,
        fast_obmc_search: 0,
        mv_cost_params: MV_COST_PARAMS {
            ref_mv: 0 as *const MV,
            full_ref_mv: fullpel_mv { row: 0, col: 0 },
            mv_cost_type: 0,
            mvjcost: 0 as *const core::ffi::c_int,
            mvcost: [0 as *const core::ffi::c_int; 2],
            error_per_bit: 0,
            sad_per_bit: 0,
        },
        sdf: None,
        sdx4df: None,
        sdx3df: None,
    };
    av1_make_default_fullpel_ms_params(
        &raw mut full_ms_params,
        cpi,
        x,
        bsize,
        &raw mut center_mv,
        start_mv,
        search_site_cfg as *const search_site_config,
        (*tpl_sf).search_method,
        0 as core::ffi::c_int,
    );
    bestsme = av1_full_pixel_search(
        start_mv,
        &raw mut full_ms_params,
        step_param,
        cond_cost_list(cpi, cost_list.as_mut_ptr()),
        &raw mut (*best_mv).as_fullmv,
        &raw mut best_mv_stats,
        0 as *mut FULLPEL_MV,
    ) as uint32_t;
    if (*tpl_sf).subpel_force_stop as core::ffi::c_int == FULL_PEL as core::ffi::c_int {
        (*best_mv).as_mv = get_mv_from_fullmv(&raw mut (*best_mv).as_fullmv);
        return bestsme;
    }
    let mut ms_params: SUBPEL_MOTION_SEARCH_PARAMS = SUBPEL_MOTION_SEARCH_PARAMS {
        allow_hp: 0,
        cost_list: 0 as *const core::ffi::c_int,
        forced_stop: 0,
        iters_per_step: 0,
        mv_limits: SubpelMvLimits {
            col_min: 0,
            col_max: 0,
            row_min: 0,
            row_max: 0,
        },
        mv_cost_params: MV_COST_PARAMS {
            ref_mv: 0 as *const MV,
            full_ref_mv: fullpel_mv { row: 0, col: 0 },
            mv_cost_type: 0,
            mvjcost: 0 as *const core::ffi::c_int,
            mvcost: [0 as *const core::ffi::c_int; 2],
            error_per_bit: 0,
            sad_per_bit: 0,
        },
        var_params: SUBPEL_SEARCH_VAR_PARAMS {
            vfp: 0 as *const aom_variance_fn_ptr_t,
            subpel_search_type: 0,
            ms_buffers: MSBuffers {
                ref_0: 0 as *const buf_2d,
                src: 0 as *const buf_2d,
                second_pred: 0 as *const uint8_t,
                mask: 0 as *const uint8_t,
                mask_stride: 0,
                inv_mask: 0,
                wsrc: 0 as *const int32_t,
                obmc_mask: 0 as *const int32_t,
            },
            w: 0,
            h: 0,
        },
    };
    av1_make_default_subpel_ms_params(
        &raw mut ms_params,
        cpi,
        x,
        bsize,
        &raw mut center_mv,
        cost_list.as_mut_ptr(),
    );
    ms_params.forced_stop = (*tpl_sf).subpel_force_stop;
    ms_params.var_params.subpel_search_type = USE_2_TAPS as core::ffi::c_int
        as SUBPEL_SEARCH_TYPE;
    ms_params.mv_cost_params.mv_cost_type = MV_COST_NONE as core::ffi::c_int
        as MV_COST_TYPE;
    best_mv_stats.err_cost = 0 as core::ffi::c_int;
    let mut subpel_start_mv: MV = get_mv_from_fullmv(&raw mut (*best_mv).as_fullmv);
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && av1_is_subpelmv_in_range(&raw mut ms_params.mv_limits, subpel_start_mv) == 0
    {
        crate::platform::ferrisma_assert_fail(
            b"av1_is_subpelmv_in_range(&ms_params.mv_limits, subpel_start_mv)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                as *const core::ffi::c_char,
            341 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 18],
                [core::ffi::c_char; 18],
            >(*b"motion_estimation\0"))
                .as_ptr(),
        );
    } else {};
    bestsme = ((*cpi).mv_search_params.find_fractional_mv_step)
        .expect(
            "non-null function pointer",
        )(
        xd,
        cm,
        &raw mut ms_params,
        subpel_start_mv,
        &raw mut best_mv_stats,
        &raw mut (*best_mv).as_mv,
        &raw mut distortion,
        &raw mut sse,
        0 as *mut int_mv,
    ) as uint32_t;
    return bestsme;
}
unsafe extern "C-unwind" fn compare_sad(
    mut a: *const core::ffi::c_void,
    mut b: *const core::ffi::c_void,
) -> core::ffi::c_int {
    let diff: core::ffi::c_int = (*(a as *mut center_mv_t)).sad
        - (*(b as *mut center_mv_t)).sad;
    if diff < 0 as core::ffi::c_int {
        return -(1 as core::ffi::c_int)
    } else if diff > 0 as core::ffi::c_int {
        return 1 as core::ffi::c_int
    }
    return 0 as core::ffi::c_int;
}
unsafe extern "C-unwind" fn is_alike_mv(
    mut candidate_mv: int_mv,
    mut center_mvs: *mut center_mv_t,
    mut center_mvs_count: core::ffi::c_int,
    mut skip_alike_starting_mv: core::ffi::c_int,
) -> core::ffi::c_int {
    let mv_diff_thr: [core::ffi::c_int; 3] = [
        1 as core::ffi::c_int,
        (8 as core::ffi::c_int) << 3 as core::ffi::c_int,
        (16 as core::ffi::c_int) << 3 as core::ffi::c_int,
    ];
    let mut thr: core::ffi::c_int = mv_diff_thr[skip_alike_starting_mv as usize];
    let mut i: core::ffi::c_int = 0;
    i = 0 as core::ffi::c_int;
    while i < center_mvs_count {
        if abs(
            (*center_mvs.offset(i as isize)).mv.as_mv.col as core::ffi::c_int
                - candidate_mv.as_mv.col as core::ffi::c_int,
        ) < thr
            && abs(
                (*center_mvs.offset(i as isize)).mv.as_mv.row as core::ffi::c_int
                    - candidate_mv.as_mv.row as core::ffi::c_int,
            ) < thr
        {
            return 1 as core::ffi::c_int;
        }
        i += 1;
    }
    return 0 as core::ffi::c_int;
}
unsafe extern "C-unwind" fn get_rate_distortion(
    mut rate_cost: *mut core::ffi::c_int,
    mut recon_error: *mut int64_t,
    mut pred_error: *mut int64_t,
    mut src_diff: *mut int16_t,
    mut coeff: *mut tran_low_t,
    mut qcoeff: *mut tran_low_t,
    mut dqcoeff: *mut tran_low_t,
    mut cm: *mut AV1_COMMON,
    mut x: *mut MACROBLOCK,
    mut ref_frame_ptr: *mut *const YV12_BUFFER_CONFIG,
    mut rec_buffer_pool: *mut *mut uint8_t,
    mut rec_stride_pool: *const core::ffi::c_int,
    mut tx_size: TX_SIZE,
    mut best_mode: PREDICTION_MODE,
    mut mi_row: core::ffi::c_int,
    mut mi_col: core::ffi::c_int,
    mut use_y_only_rate_distortion: core::ffi::c_int,
    mut do_recon: core::ffi::c_int,
    mut tpl_txfm_stats: *mut TplTxfmStats,
) {
    let mut seq_params: *const SequenceHeader = (*cm).seq_params;
    *rate_cost = 0 as core::ffi::c_int;
    *recon_error = 1 as int64_t;
    *pred_error = 1 as int64_t;
    let mut xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mut is_compound: core::ffi::c_int = (best_mode as core::ffi::c_int
        == NEW_NEWMV as core::ffi::c_int) as core::ffi::c_int;
    let mut num_planes: core::ffi::c_int = if use_y_only_rate_distortion != 0 {
        1 as core::ffi::c_int
    } else {
        MAX_MB_PLANE
    };
    let mut src_buffer_pool: [*mut uint8_t; 3] = [
        (*(*xd).cur_buf).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
        (*(*xd).cur_buf).c2rust_unnamed_4.c2rust_unnamed.u_buffer,
        (*(*xd).cur_buf).c2rust_unnamed_4.c2rust_unnamed.v_buffer,
    ];
    let src_stride_pool: [core::ffi::c_int; 3] = [
        (*(*xd).cur_buf).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        (*(*xd).cur_buf).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        (*(*xd).cur_buf).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
    ];
    let kernel: int_interpfilters = av1_broadcast_interp_filter(EIGHTTAP_REGULAR)
        as int_interpfilters;
    let mut plane: core::ffi::c_int = 0 as core::ffi::c_int;
    while plane < num_planes {
        let mut pd: *mut macroblockd_plane = &raw mut *((*xd).plane)
            .as_mut_ptr()
            .offset(plane as isize) as *mut macroblockd_plane;
        let mut bsize_plane: BLOCK_SIZE = av1_ss_size_lookup[txsize_to_bsize[tx_size
            as usize]
            as usize][(*pd).subsampling_x as usize][(*pd).subsampling_y as usize];
        let mut dst_buffer_stride: core::ffi::c_int = *rec_stride_pool
            .offset(plane as isize);
        let mut dst_mb_offset: core::ffi::c_int = (mi_row * MI_SIZE * dst_buffer_stride
            >> (*pd).subsampling_y) + (mi_col * MI_SIZE >> (*pd).subsampling_x);
        let mut dst_buffer: *mut uint8_t = (*rec_buffer_pool.offset(plane as isize))
            .offset(dst_mb_offset as isize);
        let mut ref_0: core::ffi::c_int = 0 as core::ffi::c_int;
        while ref_0 < 1 as core::ffi::c_int + is_compound {
            if is_inter_mode(best_mode) == 0 {
                av1_predict_intra_block(
                    xd,
                    (*seq_params).sb_size,
                    (*seq_params).enable_intra_edge_filter as core::ffi::c_int,
                    block_size_wide[bsize_plane as usize] as core::ffi::c_int,
                    block_size_high[bsize_plane as usize] as core::ffi::c_int,
                    max_txsize_rect_lookup[bsize_plane as usize],
                    best_mode,
                    0 as core::ffi::c_int,
                    0 as core::ffi::c_int,
                    FILTER_INTRA_MODES as core::ffi::c_int as FILTER_INTRA_MODE,
                    dst_buffer,
                    dst_buffer_stride,
                    dst_buffer,
                    dst_buffer_stride,
                    0 as core::ffi::c_int,
                    0 as core::ffi::c_int,
                    plane,
                );
            } else {
                let mut best_mv: int_mv = (**((*xd).mi)
                    .offset(0 as core::ffi::c_int as isize))
                    .mv[ref_0 as usize];
                let mut ref_buffer_pool: [*mut uint8_t; 3] = [
                    (**ref_frame_ptr.offset(ref_0 as isize))
                        .c2rust_unnamed_4
                        .c2rust_unnamed
                        .y_buffer,
                    (**ref_frame_ptr.offset(ref_0 as isize))
                        .c2rust_unnamed_4
                        .c2rust_unnamed
                        .u_buffer,
                    (**ref_frame_ptr.offset(ref_0 as isize))
                        .c2rust_unnamed_4
                        .c2rust_unnamed
                        .v_buffer,
                ];
                let mut inter_pred_params: InterPredParams = InterPredParams {
                    mode: TRANSLATION_PRED,
                    comp_mode: UNIFORM_SINGLE,
                    warp_params: WarpedMotionParams {
                        wmmat: [0; 6],
                        alpha: 0,
                        beta: 0,
                        gamma: 0,
                        delta: 0,
                        wmtype: 0,
                        invalid: 0,
                    },
                    conv_params: ConvolveParams {
                        do_average: 0,
                        dst: 0 as *mut CONV_BUF_TYPE,
                        dst_stride: 0,
                        round_0: 0,
                        round_1: 0,
                        plane: 0,
                        is_compound: 0,
                        use_dist_wtd_comp_avg: 0,
                        fwd_offset: 0,
                        bck_offset: 0,
                    },
                    interp_filter_params: [0 as *const InterpFilterParams; 2],
                    block_width: 0,
                    block_height: 0,
                    pix_row: 0,
                    pix_col: 0,
                    ref_frame_buf: buf_2d {
                        buf: 0 as *mut uint8_t,
                        buf0: 0 as *mut uint8_t,
                        width: 0,
                        height: 0,
                        stride: 0,
                    },
                    subsampling_x: 0,
                    subsampling_y: 0,
                    scale_factors: 0 as *const scale_factors,
                    bit_depth: 0,
                    use_hbd_buf: 0,
                    mask_comp: INTERINTER_COMPOUND_DATA {
                        seg_mask: 0 as *mut uint8_t,
                        wedge_index: 0,
                        wedge_sign: 0,
                        mask_type: 0,
                        type_0: 0,
                    },
                    sb_type: BLOCK_4X4,
                    is_intrabc: 0,
                    top: 0,
                    left: 0,
                };
                let mut ref_buf: buf_2d = {
                    let mut init = buf_2d {
                        buf: 0 as *mut uint8_t,
                        buf0: ref_buffer_pool[plane as usize],
                        width: if plane != 0 {
                            (**ref_frame_ptr.offset(ref_0 as isize))
                                .c2rust_unnamed
                                .c2rust_unnamed
                                .uv_width
                        } else {
                            (**ref_frame_ptr.offset(ref_0 as isize))
                                .c2rust_unnamed
                                .c2rust_unnamed
                                .y_width
                        },
                        height: if plane != 0 {
                            (**ref_frame_ptr.offset(ref_0 as isize))
                                .c2rust_unnamed_0
                                .c2rust_unnamed
                                .uv_height
                        } else {
                            (**ref_frame_ptr.offset(ref_0 as isize))
                                .c2rust_unnamed_0
                                .c2rust_unnamed
                                .y_height
                        },
                        stride: if plane != 0 {
                            (**ref_frame_ptr.offset(ref_0 as isize))
                                .c2rust_unnamed_3
                                .c2rust_unnamed
                                .uv_stride
                        } else {
                            (**ref_frame_ptr.offset(ref_0 as isize))
                                .c2rust_unnamed_3
                                .c2rust_unnamed
                                .y_stride
                        },
                    };
                    init
                };
                av1_init_inter_params(
                    &raw mut inter_pred_params,
                    block_size_wide[bsize_plane as usize] as core::ffi::c_int,
                    block_size_high[bsize_plane as usize] as core::ffi::c_int,
                    mi_row * MI_SIZE >> (*pd).subsampling_y,
                    mi_col * MI_SIZE >> (*pd).subsampling_x,
                    (*pd).subsampling_x,
                    (*pd).subsampling_y,
                    (*xd).bd,
                    is_cur_buf_hbd(xd),
                    0 as core::ffi::c_int,
                    (*xd).block_ref_scale_factors[0 as core::ffi::c_int as usize],
                    &raw mut ref_buf,
                    kernel,
                );
                if is_compound != 0 {
                    av1_init_comp_mode(&raw mut inter_pred_params);
                }
                inter_pred_params.conv_params = get_conv_params_no_round(
                    ref_0,
                    plane,
                    (*xd).tmp_conv_dst,
                    MAX_SB_SIZE,
                    is_compound,
                    (*xd).bd,
                );
                av1_enc_build_one_inter_predictor(
                    dst_buffer,
                    dst_buffer_stride,
                    &raw mut best_mv.as_mv,
                    &raw mut inter_pred_params,
                );
            }
            ref_0 += 1;
        }
        let mut src_stride: core::ffi::c_int = src_stride_pool[plane as usize];
        let mut src_mb_offset: core::ffi::c_int = (mi_row * MI_SIZE * src_stride
            >> (*pd).subsampling_y) + (mi_col * MI_SIZE >> (*pd).subsampling_x);
        let mut this_rate: core::ffi::c_int = 1 as core::ffi::c_int;
        let mut this_recon_error: int64_t = 1 as int64_t;
        let mut sse: int64_t = 0;
        txfm_quant_rdcost(
            x,
            src_diff,
            block_size_wide[bsize_plane as usize] as core::ffi::c_int,
            (src_buffer_pool[plane as usize]).offset(src_mb_offset as isize),
            src_stride,
            dst_buffer,
            dst_buffer_stride,
            coeff,
            qcoeff,
            dqcoeff,
            block_size_wide[bsize_plane as usize] as core::ffi::c_int,
            block_size_high[bsize_plane as usize] as core::ffi::c_int,
            max_txsize_rect_lookup[bsize_plane as usize],
            do_recon,
            &raw mut this_rate,
            &raw mut this_recon_error,
            &raw mut sse,
        );
        *recon_error += this_recon_error;
        *pred_error += sse;
        *rate_cost += this_rate;
        plane += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn get_inter_cost(
    mut cpi: *const AV1_COMP,
    mut xd: *mut MACROBLOCKD,
    mut src_mb_buffer: *const uint8_t,
    mut src_stride: core::ffi::c_int,
    mut tpl_tmp_buffers: *mut TplBuffers,
    mut bsize: BLOCK_SIZE,
    mut tx_size: TX_SIZE,
    mut mi_row: core::ffi::c_int,
    mut mi_col: core::ffi::c_int,
    mut rf_idx: core::ffi::c_int,
    mut rfidx_mv: *mut MV,
    mut use_pred_sad: core::ffi::c_int,
) -> int32_t {
    let bd_info: BitDepthInfo = get_bit_depth_info(xd) as BitDepthInfo;
    let mut tpl_data: *mut TplParams = &raw mut (*(*cpi).ppi).tpl_data;
    let ref_frame_ptr: *const YV12_BUFFER_CONFIG = (*tpl_data)
        .src_ref_frame[rf_idx as usize];
    let mut src_diff: *mut int16_t = (*tpl_tmp_buffers).src_diff;
    let mut coeff: *mut tran_low_t = (*tpl_tmp_buffers).coeff;
    let bw: core::ffi::c_int = (4 as core::ffi::c_int)
        << mi_size_wide_log2[bsize as usize] as core::ffi::c_int;
    let bh: core::ffi::c_int = (4 as core::ffi::c_int)
        << mi_size_high_log2[bsize as usize] as core::ffi::c_int;
    let mut inter_cost: int32_t = 0;
    if (*cpi).sf.tpl_sf.subpel_force_stop as core::ffi::c_int
        != FULL_PEL as core::ffi::c_int
    {
        let kernel: int_interpfilters = av1_broadcast_interp_filter(EIGHTTAP_REGULAR)
            as int_interpfilters;
        let mut predictor8: *mut uint8_t = (*tpl_tmp_buffers).predictor8;
        let mut predictor: *mut uint8_t = if is_cur_buf_hbd(xd) != 0 {
            (predictor8 as uintptr_t >> 1 as core::ffi::c_int) as *mut uint8_t
        } else {
            predictor8
        };
        let mut ref_buf: buf_2d = {
            let mut init = buf_2d {
                buf: 0 as *mut uint8_t,
                buf0: (*ref_frame_ptr).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
                width: (*ref_frame_ptr).c2rust_unnamed.c2rust_unnamed.y_width,
                height: (*ref_frame_ptr).c2rust_unnamed_0.c2rust_unnamed.y_height,
                stride: (*ref_frame_ptr).c2rust_unnamed_3.c2rust_unnamed.y_stride,
            };
            init
        };
        let mut inter_pred_params: InterPredParams = InterPredParams {
            mode: TRANSLATION_PRED,
            comp_mode: UNIFORM_SINGLE,
            warp_params: WarpedMotionParams {
                wmmat: [0; 6],
                alpha: 0,
                beta: 0,
                gamma: 0,
                delta: 0,
                wmtype: 0,
                invalid: 0,
            },
            conv_params: ConvolveParams {
                do_average: 0,
                dst: 0 as *mut CONV_BUF_TYPE,
                dst_stride: 0,
                round_0: 0,
                round_1: 0,
                plane: 0,
                is_compound: 0,
                use_dist_wtd_comp_avg: 0,
                fwd_offset: 0,
                bck_offset: 0,
            },
            interp_filter_params: [0 as *const InterpFilterParams; 2],
            block_width: 0,
            block_height: 0,
            pix_row: 0,
            pix_col: 0,
            ref_frame_buf: buf_2d {
                buf: 0 as *mut uint8_t,
                buf0: 0 as *mut uint8_t,
                width: 0,
                height: 0,
                stride: 0,
            },
            subsampling_x: 0,
            subsampling_y: 0,
            scale_factors: 0 as *const scale_factors,
            bit_depth: 0,
            use_hbd_buf: 0,
            mask_comp: INTERINTER_COMPOUND_DATA {
                seg_mask: 0 as *mut uint8_t,
                wedge_index: 0,
                wedge_sign: 0,
                mask_type: 0,
                type_0: 0,
            },
            sb_type: BLOCK_4X4,
            is_intrabc: 0,
            top: 0,
            left: 0,
        };
        av1_init_inter_params(
            &raw mut inter_pred_params,
            bw,
            bh,
            mi_row * MI_SIZE,
            mi_col * MI_SIZE,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            (*xd).bd,
            is_cur_buf_hbd(xd),
            0 as core::ffi::c_int,
            &raw mut (*tpl_data).sf,
            &raw mut ref_buf,
            kernel,
        );
        inter_pred_params.conv_params = get_conv_params(
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            (*xd).bd,
        );
        av1_enc_build_one_inter_predictor(
            predictor,
            bw,
            rfidx_mv,
            &raw mut inter_pred_params,
        );
        if use_pred_sad != 0 {
            inter_cost = ((*(*cpi).ppi).fn_ptr[bsize as usize].sdf)
                .expect(
                    "non-null function pointer",
                )(src_mb_buffer, src_stride, predictor, bw) as core::ffi::c_int
                as int32_t;
        } else {
            inter_cost = tpl_get_satd_cost(
                bd_info,
                src_diff,
                bw,
                src_mb_buffer,
                src_stride,
                predictor,
                bw,
                coeff,
                bw,
                bh,
                tx_size,
            );
        }
    } else {
        let mut ref_mb_offset: core::ffi::c_int = mi_row * MI_SIZE
            * (*ref_frame_ptr).c2rust_unnamed_3.c2rust_unnamed.y_stride
            + mi_col * MI_SIZE;
        let mut ref_mb: *mut uint8_t = ((*ref_frame_ptr)
            .c2rust_unnamed_4
            .c2rust_unnamed
            .y_buffer)
            .offset(ref_mb_offset as isize);
        let mut ref_stride: core::ffi::c_int = (*ref_frame_ptr)
            .c2rust_unnamed_3
            .c2rust_unnamed
            .y_stride;
        let fullmv: FULLPEL_MV = get_fullmv_from_mv(rfidx_mv) as FULLPEL_MV;
        if use_pred_sad != 0 {
            inter_cost = ((*(*cpi).ppi).fn_ptr[bsize as usize].sdf)
                .expect(
                    "non-null function pointer",
                )(
                src_mb_buffer,
                src_stride,
                &raw mut *ref_mb
                    .offset(
                        (fullmv.row as core::ffi::c_int * ref_stride
                            + fullmv.col as core::ffi::c_int) as isize,
                    ),
                ref_stride,
            ) as core::ffi::c_int as int32_t;
        } else {
            inter_cost = tpl_get_satd_cost(
                bd_info,
                src_diff,
                bw,
                src_mb_buffer,
                src_stride,
                &raw mut *ref_mb
                    .offset(
                        (fullmv.row as core::ffi::c_int * ref_stride
                            + fullmv.col as core::ffi::c_int) as isize,
                    ),
                ref_stride,
                coeff,
                bw,
                bh,
                tx_size,
            );
        }
    }
    return inter_cost;
}
#[inline]
unsafe extern "C-unwind" fn mode_estimation(
    mut cpi: *mut AV1_COMP,
    mut tpl_txfm_stats: *mut TplTxfmStats,
    mut tpl_tmp_buffers: *mut TplBuffers,
    mut x: *mut MACROBLOCK,
    mut mi_row: core::ffi::c_int,
    mut mi_col: core::ffi::c_int,
    mut bsize: BLOCK_SIZE,
    mut tx_size: TX_SIZE,
    mut tpl_stats: *mut TplDepStats,
) {
    let mut cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mut gf_group: *const GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let mut tpl_sf: *mut TPL_SPEED_FEATURES = &raw mut (*cpi).sf.tpl_sf;
    let mut xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let bd_info: BitDepthInfo = get_bit_depth_info(xd) as BitDepthInfo;
    let mut tpl_data: *mut TplParams = &raw mut (*(*cpi).ppi).tpl_data;
    let mut tpl_frame: *mut TplDepFrame = &raw mut *((*tpl_data).tpl_frame)
        .offset((*tpl_data).frame_idx as isize) as *mut TplDepFrame;
    let block_mis_log2: uint8_t = (*tpl_data).tpl_stats_block_mis_log2;
    let bw: core::ffi::c_int = (4 as core::ffi::c_int)
        << mi_size_wide_log2[bsize as usize] as core::ffi::c_int;
    let bh: core::ffi::c_int = (4 as core::ffi::c_int)
        << mi_size_high_log2[bsize as usize] as core::ffi::c_int;
    let mut best_intra_cost: int32_t = INT32_MAX as int32_t;
    let mut intra_cost: int32_t = 0;
    let mut best_mode: PREDICTION_MODE = DC_PRED as core::ffi::c_int as PREDICTION_MODE;
    let mb_y_offset: core::ffi::c_int = mi_row * MI_SIZE
        * (*(*xd).cur_buf).c2rust_unnamed_3.c2rust_unnamed.y_stride + mi_col * MI_SIZE;
    let mut src_mb_buffer: *mut uint8_t = ((*(*xd).cur_buf)
        .c2rust_unnamed_4
        .c2rust_unnamed
        .y_buffer)
        .offset(mb_y_offset as isize);
    let src_stride: core::ffi::c_int = (*(*xd).cur_buf)
        .c2rust_unnamed_3
        .c2rust_unnamed
        .y_stride;
    let src_width: core::ffi::c_int = (*(*xd).cur_buf)
        .c2rust_unnamed
        .c2rust_unnamed
        .y_width;
    let mut dst_mb_offset: core::ffi::c_int = mi_row * MI_SIZE
        * (*(*tpl_frame).rec_picture).c2rust_unnamed_3.c2rust_unnamed.y_stride
        + mi_col * MI_SIZE;
    let mut dst_buffer: *mut uint8_t = ((*(*tpl_frame).rec_picture)
        .c2rust_unnamed_4
        .c2rust_unnamed
        .y_buffer)
        .offset(dst_mb_offset as isize);
    let mut dst_buffer_stride: core::ffi::c_int = (*(*tpl_frame).rec_picture)
        .c2rust_unnamed_3
        .c2rust_unnamed
        .y_stride;
    let mut use_y_only_rate_distortion: core::ffi::c_int = (*tpl_sf)
        .use_y_only_rate_distortion;
    let mut rec_buffer_pool: [*mut uint8_t; 3] = [
        (*(*tpl_frame).rec_picture).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
        (*(*tpl_frame).rec_picture).c2rust_unnamed_4.c2rust_unnamed.u_buffer,
        (*(*tpl_frame).rec_picture).c2rust_unnamed_4.c2rust_unnamed.v_buffer,
    ];
    let rec_stride_pool: [core::ffi::c_int; 3] = [
        (*(*tpl_frame).rec_picture).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        (*(*tpl_frame).rec_picture).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        (*(*tpl_frame).rec_picture).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
    ];
    let mut plane: core::ffi::c_int = 1 as core::ffi::c_int;
    while plane < MAX_MB_PLANE {
        let mut pd: *mut macroblockd_plane = &raw mut *((*xd).plane)
            .as_mut_ptr()
            .offset(plane as isize) as *mut macroblockd_plane;
        (*pd).subsampling_x = (*(*xd).cur_buf).subsampling_x;
        (*pd).subsampling_y = (*(*xd).cur_buf).subsampling_y;
        plane += 1;
    }
    let mut predictor8: *mut uint8_t = (*tpl_tmp_buffers).predictor8;
    let mut src_diff: *mut int16_t = (*tpl_tmp_buffers).src_diff;
    let mut coeff: *mut tran_low_t = (*tpl_tmp_buffers).coeff;
    let mut qcoeff: *mut tran_low_t = (*tpl_tmp_buffers).qcoeff;
    let mut dqcoeff: *mut tran_low_t = (*tpl_tmp_buffers).dqcoeff;
    let mut predictor: *mut uint8_t = if is_cur_buf_hbd(xd) != 0 {
        (predictor8 as uintptr_t >> 1 as core::ffi::c_int) as *mut uint8_t
    } else {
        predictor8
    };
    let mut recon_error: int64_t = 1 as int64_t;
    let mut pred_error: int64_t = 1 as int64_t;
    memset(
        tpl_stats as *mut core::ffi::c_void,
        0 as core::ffi::c_int,
        ::core::mem::size_of::<TplDepStats>() as size_t,
    );
    (*tpl_stats).ref_frame_index[0 as core::ffi::c_int as usize] = -(1
        as core::ffi::c_int) as int8_t;
    (*tpl_stats).ref_frame_index[1 as core::ffi::c_int as usize] = -(1
        as core::ffi::c_int) as int8_t;
    let mi_width: core::ffi::c_int = mi_size_wide[bsize as usize] as core::ffi::c_int;
    let mi_height: core::ffi::c_int = mi_size_high[bsize as usize] as core::ffi::c_int;
    set_mode_info_offsets(
        &raw mut (*cpi).common.mi_params,
        &raw mut (*cpi).mbmi_ext_info,
        x,
        xd,
        mi_row,
        mi_col,
    );
    set_mi_row_col(
        xd,
        &raw mut (*xd).tile,
        mi_row,
        mi_height,
        mi_col,
        mi_width,
        (*cm).mi_params.mi_rows,
        (*cm).mi_params.mi_cols,
    );
    set_plane_n4(
        xd,
        mi_size_wide[bsize as usize] as core::ffi::c_int,
        mi_size_high[bsize as usize] as core::ffi::c_int,
        av1_num_planes(cm),
    );
    (**((*xd).mi).offset(0 as core::ffi::c_int as isize)).bsize = bsize;
    (**((*xd).mi).offset(0 as core::ffi::c_int as isize)).motion_mode = SIMPLE_TRANSLATION
        as core::ffi::c_int as MOTION_MODE;
    (**((*xd).mi).offset(0 as core::ffi::c_int as isize))
        .ref_frame[0 as core::ffi::c_int as usize] = INTRA_FRAME as core::ffi::c_int
        as MV_REFERENCE_FRAME;
    if (*xd).left_available as core::ffi::c_int != 0
        && mi_row + tx_size_high_unit[tx_size as usize] < (*xd).tile.mi_row_end
    {
        if is_cur_buf_hbd(xd) != 0 {
            let mut dst: *mut uint16_t = ((dst_buffer as uintptr_t)
                << 1 as core::ffi::c_int) as *mut uint16_t;
            let mut i: core::ffi::c_int = 0 as core::ffi::c_int;
            while i < bw {
                *dst
                    .offset(
                        ((bw + i) * dst_buffer_stride - 1 as core::ffi::c_int) as isize,
                    ) = *dst
                    .offset(
                        ((bw - 1 as core::ffi::c_int) * dst_buffer_stride
                            - 1 as core::ffi::c_int) as isize,
                    );
                i += 1;
            }
        } else {
            let mut i_0: core::ffi::c_int = 0 as core::ffi::c_int;
            while i_0 < bw {
                *dst_buffer
                    .offset(
                        ((bw + i_0) * dst_buffer_stride - 1 as core::ffi::c_int) as isize,
                    ) = *dst_buffer
                    .offset(
                        ((bw - 1 as core::ffi::c_int) * dst_buffer_stride
                            - 1 as core::ffi::c_int) as isize,
                    );
                i_0 += 1;
            }
        }
    }
    let last_intra_mode: PREDICTION_MODE = (if (*tpl_sf).prune_intra_modes != 0 {
        D45_PRED as core::ffi::c_int
    } else {
        INTRA_MODE_END as core::ffi::c_int
    }) as PREDICTION_MODE;
    let mut seq_params: *const SequenceHeader = (*cm).seq_params;
    let mut mode: PREDICTION_MODE = INTRA_MODE_START as core::ffi::c_int
        as PREDICTION_MODE;
    while (mode as core::ffi::c_int) < last_intra_mode as core::ffi::c_int {
        av1_predict_intra_block(
            xd,
            (*seq_params).sb_size,
            (*seq_params).enable_intra_edge_filter as core::ffi::c_int,
            block_size_wide[bsize as usize] as core::ffi::c_int,
            block_size_high[bsize as usize] as core::ffi::c_int,
            tx_size,
            mode,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            FILTER_INTRA_MODES as core::ffi::c_int as FILTER_INTRA_MODE,
            dst_buffer,
            dst_buffer_stride,
            predictor,
            bw,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        );
        if (*tpl_frame).use_pred_sad != 0 {
            intra_cost = ((*(*cpi).ppi).fn_ptr[bsize as usize].sdf)
                .expect(
                    "non-null function pointer",
                )(src_mb_buffer, src_stride, predictor, bw) as int32_t;
        } else {
            intra_cost = tpl_get_satd_cost(
                bd_info,
                src_diff,
                bw,
                src_mb_buffer,
                src_stride,
                predictor,
                bw,
                coeff,
                bw,
                bh,
                tx_size,
            );
        }
        if intra_cost < best_intra_cost {
            best_intra_cost = intra_cost;
            best_mode = mode;
        }
        mode = mode.wrapping_add(1);
    }
    if (*tpl_frame).use_pred_sad != 0 {
        av1_predict_intra_block(
            xd,
            (*seq_params).sb_size,
            (*seq_params).enable_intra_edge_filter as core::ffi::c_int,
            block_size_wide[bsize as usize] as core::ffi::c_int,
            block_size_high[bsize as usize] as core::ffi::c_int,
            tx_size,
            best_mode,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            FILTER_INTRA_MODES as core::ffi::c_int as FILTER_INTRA_MODE,
            dst_buffer,
            dst_buffer_stride,
            predictor,
            bw,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
        );
        best_intra_cost = tpl_get_satd_cost(
            bd_info,
            src_diff,
            bw,
            src_mb_buffer,
            src_stride,
            predictor,
            bw,
            coeff,
            bw,
            bh,
            tx_size,
        );
    }
    let mut rate_cost: core::ffi::c_int = 1 as core::ffi::c_int;
    if (*cpi).use_ducky_encode != 0 {
        get_rate_distortion(
            &raw mut rate_cost,
            &raw mut recon_error,
            &raw mut pred_error,
            src_diff,
            coeff,
            qcoeff,
            dqcoeff,
            cm,
            x,
            0 as *mut *const YV12_BUFFER_CONFIG,
            rec_buffer_pool.as_mut_ptr(),
            rec_stride_pool.as_ptr(),
            tx_size,
            best_mode,
            mi_row,
            mi_col,
            use_y_only_rate_distortion,
            1 as core::ffi::c_int,
            0 as *mut TplTxfmStats,
        );
        (*tpl_stats).intra_dist = recon_error << TPL_DEP_COST_SCALE_LOG2;
        (*tpl_stats).intra_sse = pred_error << TPL_DEP_COST_SCALE_LOG2;
        (*tpl_stats).intra_rate = rate_cost as int32_t;
    }
    (**((*xd).mi).offset(0 as core::ffi::c_int as isize))
        .ref_frame[0 as core::ffi::c_int as usize] = INTRA_FRAME as core::ffi::c_int
        as MV_REFERENCE_FRAME;
    (**((*xd).mi).offset(0 as core::ffi::c_int as isize))
        .ref_frame[1 as core::ffi::c_int as usize] = NONE_FRAME as core::ffi::c_int
        as MV_REFERENCE_FRAME;
    let fresh8 = &raw mut **((*xd).mi).offset(0 as core::ffi::c_int as isize);
    (*fresh8).set_compound_idx(1 as uint8_t as uint8_t);
    let mut best_rf_idx: core::ffi::c_int = -(1 as core::ffi::c_int);
    let mut best_mv: [int_mv; 2] = [int_mv { as_int: 0 }; 2];
    let mut inter_cost: int32_t = 0;
    let mut best_inter_cost: int32_t = INT32_MAX as int32_t;
    let mut rf_idx: core::ffi::c_int = 0;
    let mut single_mv: [int_mv; 7] = [int_mv { as_int: 0 }; 7];
    best_mv[0 as core::ffi::c_int as usize].as_int = INVALID_MV as uint32_t;
    best_mv[1 as core::ffi::c_int as usize].as_int = INVALID_MV as uint32_t;
    rf_idx = 0 as core::ffi::c_int;
    while rf_idx < INTER_REFS_PER_FRAME as core::ffi::c_int {
        single_mv[rf_idx as usize].as_int = INVALID_MV as uint32_t;
        if ((*tpl_data).ref_frame[rf_idx as usize]).is_null()
            || ((*tpl_data).src_ref_frame[rf_idx as usize]).is_null()
        {
            (*tpl_stats).mv[rf_idx as usize].as_int = INVALID_MV as uint32_t;
        } else {
            let mut ref_frame_ptr: *const YV12_BUFFER_CONFIG = (*tpl_data)
                .src_ref_frame[rf_idx as usize];
            let ref_mb_offset: core::ffi::c_int = mi_row * MI_SIZE
                * (*ref_frame_ptr).c2rust_unnamed_3.c2rust_unnamed.y_stride
                + mi_col * MI_SIZE;
            let mut ref_mb: *mut uint8_t = ((*ref_frame_ptr)
                .c2rust_unnamed_4
                .c2rust_unnamed
                .y_buffer)
                .offset(ref_mb_offset as isize);
            let ref_stride: core::ffi::c_int = (*ref_frame_ptr)
                .c2rust_unnamed_3
                .c2rust_unnamed
                .y_stride;
            let ref_width: core::ffi::c_int = (*ref_frame_ptr)
                .c2rust_unnamed
                .c2rust_unnamed
                .y_width;
            let mut best_rfidx_mv: int_mv = int_mv {
                as_int: 0 as core::ffi::c_int as uint32_t,
            };
            let mut bestsme: uint32_t = UINT32_MAX as uint32_t;
            let mut center_mvs: [center_mv_t; 4] = [
                {
                    let mut init = center_mv_t {
                        mv: int_mv {
                            as_int: 0 as core::ffi::c_int as uint32_t,
                        },
                        sad: INT_MAX,
                    };
                    init
                },
                {
                    let mut init = center_mv_t {
                        mv: int_mv {
                            as_int: 0 as core::ffi::c_int as uint32_t,
                        },
                        sad: INT_MAX,
                    };
                    init
                },
                {
                    let mut init = center_mv_t {
                        mv: int_mv {
                            as_int: 0 as core::ffi::c_int as uint32_t,
                        },
                        sad: INT_MAX,
                    };
                    init
                },
                {
                    let mut init = center_mv_t {
                        mv: int_mv {
                            as_int: 0 as core::ffi::c_int as uint32_t,
                        },
                        sad: INT_MAX,
                    };
                    init
                },
            ];
            let mut refmv_count: core::ffi::c_int = 1 as core::ffi::c_int;
            let mut idx: core::ffi::c_int = 0;
            if (*xd).up_available {
                let mut ref_tpl_stats: *mut TplDepStats = &raw mut *((*tpl_frame)
                    .tpl_stats_ptr)
                    .offset(
                        (av1_tpl_ptr_pos
                            as unsafe extern "C-unwind" fn(
                                core::ffi::c_int,
                                core::ffi::c_int,
                                core::ffi::c_int,
                                uint8_t,
                            ) -> core::ffi::c_int)(
                            mi_row - mi_height,
                            mi_col,
                            (*tpl_frame).stride,
                            block_mis_log2,
                        ) as isize,
                    ) as *mut TplDepStats;
                if is_alike_mv(
                    (*ref_tpl_stats).mv[rf_idx as usize],
                    center_mvs.as_mut_ptr(),
                    refmv_count,
                    (*tpl_sf).skip_alike_starting_mv,
                ) == 0
                {
                    center_mvs[refmv_count as usize].mv.as_int = (*ref_tpl_stats)
                        .mv[rf_idx as usize]
                        .as_int;
                    refmv_count += 1;
                }
            }
            if (*xd).left_available {
                let mut ref_tpl_stats_0: *mut TplDepStats = &raw mut *((*tpl_frame)
                    .tpl_stats_ptr)
                    .offset(
                        (av1_tpl_ptr_pos
                            as unsafe extern "C-unwind" fn(
                                core::ffi::c_int,
                                core::ffi::c_int,
                                core::ffi::c_int,
                                uint8_t,
                            ) -> core::ffi::c_int)(
                            mi_row,
                            mi_col - mi_width,
                            (*tpl_frame).stride,
                            block_mis_log2,
                        ) as isize,
                    ) as *mut TplDepStats;
                if is_alike_mv(
                    (*ref_tpl_stats_0).mv[rf_idx as usize],
                    center_mvs.as_mut_ptr(),
                    refmv_count,
                    (*tpl_sf).skip_alike_starting_mv,
                ) == 0
                {
                    center_mvs[refmv_count as usize].mv.as_int = (*ref_tpl_stats_0)
                        .mv[rf_idx as usize]
                        .as_int;
                    refmv_count += 1;
                }
            }
            if (*xd).up_available as core::ffi::c_int != 0
                && mi_col + mi_width < (*xd).tile.mi_col_end
            {
                let mut ref_tpl_stats_1: *mut TplDepStats = &raw mut *((*tpl_frame)
                    .tpl_stats_ptr)
                    .offset(
                        (av1_tpl_ptr_pos
                            as unsafe extern "C-unwind" fn(
                                core::ffi::c_int,
                                core::ffi::c_int,
                                core::ffi::c_int,
                                uint8_t,
                            ) -> core::ffi::c_int)(
                            mi_row - mi_height,
                            mi_col + mi_width,
                            (*tpl_frame).stride,
                            block_mis_log2,
                        ) as isize,
                    ) as *mut TplDepStats;
                if is_alike_mv(
                    (*ref_tpl_stats_1).mv[rf_idx as usize],
                    center_mvs.as_mut_ptr(),
                    refmv_count,
                    (*tpl_sf).skip_alike_starting_mv,
                ) == 0
                {
                    center_mvs[refmv_count as usize].mv.as_int = (*ref_tpl_stats_1)
                        .mv[rf_idx as usize]
                        .as_int;
                    refmv_count += 1;
                }
            }
            if (*tpl_sf).prune_starting_mv != 0 && refmv_count > 1 as core::ffi::c_int {
                idx = 0 as core::ffi::c_int;
                while idx < refmv_count {
                    let mut mv: FULLPEL_MV = get_fullmv_from_mv(
                        &raw mut (*center_mvs.as_mut_ptr().offset(idx as isize)).mv.as_mv,
                    );
                    clamp_fullmv(&raw mut mv, &raw mut (*x).mv_limits);
                    center_mvs[idx as usize].sad = ((*(*cpi).ppi)
                        .fn_ptr[bsize as usize]
                        .sdf)
                        .expect(
                            "non-null function pointer",
                        )(
                        src_mb_buffer,
                        src_stride,
                        &raw mut *ref_mb
                            .offset(
                                (mv.row as core::ffi::c_int * ref_stride
                                    + mv.col as core::ffi::c_int) as isize,
                            ),
                        ref_stride,
                    ) as core::ffi::c_int;
                    idx += 1;
                }
                qsort(
                    center_mvs.as_mut_ptr() as *mut core::ffi::c_void,
                    refmv_count as size_t,
                    ::core::mem::size_of::<center_mv_t>() as size_t,
                    Some(
                        compare_sad
                            as unsafe extern "C-unwind" fn(
                                *const core::ffi::c_void,
                                *const core::ffi::c_void,
                            ) -> core::ffi::c_int,
                    ),
                );
                refmv_count = if 4 as core::ffi::c_int - (*tpl_sf).prune_starting_mv
                    < refmv_count
                {
                    4 as core::ffi::c_int - (*tpl_sf).prune_starting_mv
                } else {
                    refmv_count
                };
                if refmv_count > 1 as core::ffi::c_int {
                    let mut last_sad: core::ffi::c_int = center_mvs[(refmv_count
                            - 1 as core::ffi::c_int) as usize]
                        .sad;
                    let mut second_to_last_sad: core::ffi::c_int = center_mvs[(refmv_count
                            - 2 as core::ffi::c_int) as usize]
                        .sad;
                    if (last_sad - second_to_last_sad) * 5 as core::ffi::c_int
                        > second_to_last_sad
                    {
                        refmv_count -= 1;
                    }
                }
            }
            idx = 0 as core::ffi::c_int;
            while idx < refmv_count {
                let mut this_mv: int_mv = int_mv { as_int: 0 };
                let mut thissme: uint32_t = motion_estimation(
                    cpi,
                    x,
                    src_mb_buffer,
                    ref_mb,
                    src_stride,
                    ref_stride,
                    src_width,
                    ref_width,
                    bsize,
                    center_mvs[idx as usize].mv.as_mv,
                    &raw mut this_mv,
                );
                if thissme < bestsme {
                    bestsme = thissme;
                    best_rfidx_mv = this_mv;
                }
                idx += 1;
            }
            (*tpl_stats).mv[rf_idx as usize].as_int = best_rfidx_mv.as_int;
            single_mv[rf_idx as usize] = best_rfidx_mv;
            inter_cost = get_inter_cost(
                cpi,
                xd,
                src_mb_buffer,
                src_stride,
                tpl_tmp_buffers,
                bsize,
                tx_size,
                mi_row,
                mi_col,
                rf_idx,
                &raw mut best_rfidx_mv.as_mv,
                (*tpl_frame).use_pred_sad,
            );
            (*tpl_stats).pred_error[rf_idx as usize] = (if 1 as int32_t > inter_cost {
                1 as int32_t
            } else {
                inter_cost
            }) as int64_t;
            if inter_cost < best_inter_cost
                && ((*tpl_data).prev_gop_arf_disp_order < 0 as int64_t
                    || (*tpl_data).src_ref_frame[rf_idx as usize]
                        != (*tpl_data).ref_frame[rf_idx as usize])
            {
                best_rf_idx = rf_idx;
                best_inter_cost = inter_cost;
                best_mv[0 as core::ffi::c_int as usize].as_int = best_rfidx_mv.as_int;
            }
        }
        rf_idx += 1;
    }
    if best_inter_cost < INT32_MAX as int32_t && (*tpl_frame).use_pred_sad != 0 {
        if cfg!(debug_assertions) as core::ffi::c_int != 0
            && !(best_rf_idx != -(1 as core::ffi::c_int))
        {
            crate::platform::ferrisma_assert_fail(
                b"best_rf_idx != -1\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                    as *const core::ffi::c_char,
                886 as core::ffi::c_uint,
                (::core::mem::transmute::<
                    [u8; 16],
                    [core::ffi::c_char; 16],
                >(*b"mode_estimation\0"))
                    .as_ptr(),
            );
        } else {};
        best_inter_cost = get_inter_cost(
            cpi,
            xd,
            src_mb_buffer,
            src_stride,
            tpl_tmp_buffers,
            bsize,
            tx_size,
            mi_row,
            mi_col,
            best_rf_idx,
            &raw mut (*best_mv.as_mut_ptr().offset(0 as core::ffi::c_int as isize)).as_mv,
            0 as core::ffi::c_int,
        );
    }
    if best_rf_idx != -(1 as core::ffi::c_int) && best_inter_cost < best_intra_cost {
        best_mode = NEWMV as core::ffi::c_int as PREDICTION_MODE;
        (**((*xd).mi).offset(0 as core::ffi::c_int as isize))
            .ref_frame[0 as core::ffi::c_int as usize] = (best_rf_idx
            + LAST_FRAME as core::ffi::c_int) as MV_REFERENCE_FRAME;
        (**((*xd).mi).offset(0 as core::ffi::c_int as isize))
            .mv[0 as core::ffi::c_int as usize]
            .as_int = best_mv[0 as core::ffi::c_int as usize].as_int;
    }
    let mut comp_ref_frames: [[core::ffi::c_int; 2]; 3] = [
        [0 as core::ffi::c_int, 4 as core::ffi::c_int],
        [0 as core::ffi::c_int, 6 as core::ffi::c_int],
        [3 as core::ffi::c_int, 6 as core::ffi::c_int],
    ];
    let mut start_rf: core::ffi::c_int = 0 as core::ffi::c_int;
    let mut end_rf: core::ffi::c_int = 3 as core::ffi::c_int;
    if (*tpl_sf).allow_compound_pred == 0 {
        end_rf = 0 as core::ffi::c_int;
    }
    (*xd).mi_row = mi_row;
    (*xd).mi_col = mi_col;
    let mut best_cmp_rf_idx: core::ffi::c_int = -(1 as core::ffi::c_int);
    let kernel: int_interpfilters = av1_broadcast_interp_filter(EIGHTTAP_REGULAR)
        as int_interpfilters;
    let mut cmp_rf_idx: core::ffi::c_int = start_rf;
    while cmp_rf_idx < end_rf {
        let mut rf_idx0: core::ffi::c_int = comp_ref_frames[cmp_rf_idx
            as usize][0 as core::ffi::c_int as usize];
        let mut rf_idx1: core::ffi::c_int = comp_ref_frames[cmp_rf_idx
            as usize][1 as core::ffi::c_int as usize];
        if !(((*tpl_data).ref_frame[rf_idx0 as usize]).is_null()
            || ((*tpl_data).src_ref_frame[rf_idx0 as usize]).is_null()
            || ((*tpl_data).ref_frame[rf_idx1 as usize]).is_null()
            || ((*tpl_data).src_ref_frame[rf_idx1 as usize]).is_null())
        {
            let mut ref_frame_ptr_0: [*const YV12_BUFFER_CONFIG; 2] = [
                (*tpl_data).src_ref_frame[rf_idx0 as usize],
                (*tpl_data).src_ref_frame[rf_idx1 as usize],
            ];
            (**((*xd).mi).offset(0 as core::ffi::c_int as isize))
                .ref_frame[0 as core::ffi::c_int as usize] = (rf_idx0
                + LAST_FRAME as core::ffi::c_int) as MV_REFERENCE_FRAME;
            (**((*xd).mi).offset(0 as core::ffi::c_int as isize))
                .ref_frame[1 as core::ffi::c_int as usize] = (rf_idx1
                + LAST_FRAME as core::ffi::c_int) as MV_REFERENCE_FRAME;
            (**((*xd).mi).offset(0 as core::ffi::c_int as isize)).mode = NEW_NEWMV
                as core::ffi::c_int as PREDICTION_MODE;
            let ref_frame_type: int8_t = av1_ref_frame_type(
                ((**((*xd).mi).offset(0 as core::ffi::c_int as isize)).ref_frame)
                    .as_mut_ptr(),
            ) as int8_t;
            let mut this_ref_mv_stack: *mut CANDIDATE_MV = ((*x)
                .mbmi_ext
                .ref_mv_stack[ref_frame_type as usize])
                .as_mut_ptr();
            (*this_ref_mv_stack
                .offset(
                    (**((*xd).mi).offset(0 as core::ffi::c_int as isize)).ref_mv_idx()
                        as isize,
                ))
                .this_mv = single_mv[rf_idx0 as usize];
            (*this_ref_mv_stack
                .offset(
                    (**((*xd).mi).offset(0 as core::ffi::c_int as isize)).ref_mv_idx()
                        as isize,
                ))
                .comp_mv = single_mv[rf_idx1 as usize];
            let mut yv12_mb: [[buf_2d; 3]; 2] = [[buf_2d {
                buf: 0 as *mut uint8_t,
                buf0: 0 as *mut uint8_t,
                width: 0,
                height: 0,
                stride: 0,
            }; 3]; 2];
            let mut i_1: core::ffi::c_int = 0 as core::ffi::c_int;
            while i_1 < 2 as core::ffi::c_int {
                av1_setup_pred_block(
                    xd,
                    (yv12_mb[i_1 as usize]).as_mut_ptr(),
                    ref_frame_ptr_0[i_1 as usize],
                    (*xd).block_ref_scale_factors[i_1 as usize],
                    (*xd).block_ref_scale_factors[i_1 as usize],
                    MAX_MB_PLANE,
                );
                let mut plane_0: core::ffi::c_int = 0 as core::ffi::c_int;
                while plane_0 < MAX_MB_PLANE {
                    (*xd).plane[plane_0 as usize].pre[i_1 as usize] = yv12_mb[i_1
                        as usize][plane_0 as usize];
                    plane_0 += 1;
                }
                i_1 += 1;
            }
            let mut tmp_mv: [int_mv; 2] = [
                single_mv[rf_idx0 as usize],
                single_mv[rf_idx1 as usize],
            ];
            let mut rate_mv: core::ffi::c_int = 0;
            av1_joint_motion_search(
                cpi,
                x,
                bsize,
                tmp_mv.as_mut_ptr(),
                0 as *const uint8_t,
                0 as core::ffi::c_int,
                &raw mut rate_mv,
                ((*cpi).sf.mv_sf.disable_second_mv == 0) as core::ffi::c_int,
                NUM_JOINT_ME_REFINE_ITER,
                true_0 != 0,
            );
            let mut ref_0: core::ffi::c_int = 0 as core::ffi::c_int;
            while ref_0 < 2 as core::ffi::c_int {
                let mut ref_buf: buf_2d = {
                    let mut init = buf_2d {
                        buf: 0 as *mut uint8_t,
                        buf0: (*ref_frame_ptr_0[ref_0 as usize])
                            .c2rust_unnamed_4
                            .c2rust_unnamed
                            .y_buffer,
                        width: (*ref_frame_ptr_0[ref_0 as usize])
                            .c2rust_unnamed
                            .c2rust_unnamed
                            .y_width,
                        height: (*ref_frame_ptr_0[ref_0 as usize])
                            .c2rust_unnamed_0
                            .c2rust_unnamed
                            .y_height,
                        stride: (*ref_frame_ptr_0[ref_0 as usize])
                            .c2rust_unnamed_3
                            .c2rust_unnamed
                            .y_stride,
                    };
                    init
                };
                let mut inter_pred_params: InterPredParams = InterPredParams {
                    mode: TRANSLATION_PRED,
                    comp_mode: UNIFORM_SINGLE,
                    warp_params: WarpedMotionParams {
                        wmmat: [0; 6],
                        alpha: 0,
                        beta: 0,
                        gamma: 0,
                        delta: 0,
                        wmtype: 0,
                        invalid: 0,
                    },
                    conv_params: ConvolveParams {
                        do_average: 0,
                        dst: 0 as *mut CONV_BUF_TYPE,
                        dst_stride: 0,
                        round_0: 0,
                        round_1: 0,
                        plane: 0,
                        is_compound: 0,
                        use_dist_wtd_comp_avg: 0,
                        fwd_offset: 0,
                        bck_offset: 0,
                    },
                    interp_filter_params: [0 as *const InterpFilterParams; 2],
                    block_width: 0,
                    block_height: 0,
                    pix_row: 0,
                    pix_col: 0,
                    ref_frame_buf: buf_2d {
                        buf: 0 as *mut uint8_t,
                        buf0: 0 as *mut uint8_t,
                        width: 0,
                        height: 0,
                        stride: 0,
                    },
                    subsampling_x: 0,
                    subsampling_y: 0,
                    scale_factors: 0 as *const scale_factors,
                    bit_depth: 0,
                    use_hbd_buf: 0,
                    mask_comp: INTERINTER_COMPOUND_DATA {
                        seg_mask: 0 as *mut uint8_t,
                        wedge_index: 0,
                        wedge_sign: 0,
                        mask_type: 0,
                        type_0: 0,
                    },
                    sb_type: BLOCK_4X4,
                    is_intrabc: 0,
                    top: 0,
                    left: 0,
                };
                av1_init_inter_params(
                    &raw mut inter_pred_params,
                    bw,
                    bh,
                    mi_row * MI_SIZE,
                    mi_col * MI_SIZE,
                    0 as core::ffi::c_int,
                    0 as core::ffi::c_int,
                    (*xd).bd,
                    is_cur_buf_hbd(xd),
                    0 as core::ffi::c_int,
                    &raw mut (*tpl_data).sf,
                    &raw mut ref_buf,
                    kernel,
                );
                av1_init_comp_mode(&raw mut inter_pred_params);
                inter_pred_params.conv_params = get_conv_params_no_round(
                    ref_0,
                    0 as core::ffi::c_int,
                    (*xd).tmp_conv_dst,
                    MAX_SB_SIZE,
                    1 as core::ffi::c_int,
                    (*xd).bd,
                );
                av1_enc_build_one_inter_predictor(
                    predictor,
                    bw,
                    &raw mut (*tmp_mv.as_mut_ptr().offset(ref_0 as isize)).as_mv,
                    &raw mut inter_pred_params,
                );
                ref_0 += 1;
            }
            inter_cost = tpl_get_satd_cost(
                bd_info,
                src_diff,
                bw,
                src_mb_buffer,
                src_stride,
                predictor,
                bw,
                coeff,
                bw,
                bh,
                tx_size,
            );
            if inter_cost < best_inter_cost
                && ((*tpl_data).prev_gop_arf_disp_order < 0 as int64_t
                    || (*tpl_data).src_ref_frame[rf_idx0 as usize]
                        != (*tpl_data).ref_frame[rf_idx0 as usize]
                        && (*tpl_data).src_ref_frame[rf_idx1 as usize]
                            != (*tpl_data).ref_frame[rf_idx1 as usize])
            {
                best_cmp_rf_idx = cmp_rf_idx;
                best_inter_cost = inter_cost;
                best_mv[0 as core::ffi::c_int as usize] = tmp_mv[0 as core::ffi::c_int
                    as usize];
                best_mv[1 as core::ffi::c_int as usize] = tmp_mv[1 as core::ffi::c_int
                    as usize];
            }
        }
        cmp_rf_idx += 1;
    }
    if best_cmp_rf_idx != -(1 as core::ffi::c_int) && best_inter_cost < best_intra_cost {
        best_mode = NEW_NEWMV as core::ffi::c_int as PREDICTION_MODE;
        let best_rf_idx0: core::ffi::c_int = comp_ref_frames[best_cmp_rf_idx
            as usize][0 as core::ffi::c_int as usize];
        let best_rf_idx1: core::ffi::c_int = comp_ref_frames[best_cmp_rf_idx
            as usize][1 as core::ffi::c_int as usize];
        (**((*xd).mi).offset(0 as core::ffi::c_int as isize))
            .ref_frame[0 as core::ffi::c_int as usize] = (best_rf_idx0
            + LAST_FRAME as core::ffi::c_int) as MV_REFERENCE_FRAME;
        (**((*xd).mi).offset(0 as core::ffi::c_int as isize))
            .ref_frame[1 as core::ffi::c_int as usize] = (best_rf_idx1
            + LAST_FRAME as core::ffi::c_int) as MV_REFERENCE_FRAME;
    }
    if best_inter_cost < INT32_MAX as int32_t && is_inter_mode(best_mode) != 0 {
        (**((*xd).mi).offset(0 as core::ffi::c_int as isize))
            .mv[0 as core::ffi::c_int as usize]
            .as_int = best_mv[0 as core::ffi::c_int as usize].as_int;
        (**((*xd).mi).offset(0 as core::ffi::c_int as isize))
            .mv[1 as core::ffi::c_int as usize]
            .as_int = best_mv[1 as core::ffi::c_int as usize].as_int;
        let mut ref_frame_ptr_1: [*const YV12_BUFFER_CONFIG; 2] = [
            if best_cmp_rf_idx >= 0 as core::ffi::c_int {
                (*tpl_data)
                    .src_ref_frame[comp_ref_frames[best_cmp_rf_idx
                    as usize][0 as core::ffi::c_int as usize] as usize]
            } else {
                (*tpl_data).src_ref_frame[best_rf_idx as usize]
            },
            if best_cmp_rf_idx >= 0 as core::ffi::c_int {
                (*tpl_data)
                    .src_ref_frame[comp_ref_frames[best_cmp_rf_idx
                    as usize][1 as core::ffi::c_int as usize] as usize]
            } else {
                0 as *const YV12_BUFFER_CONFIG
            },
        ];
        rate_cost = 1 as core::ffi::c_int;
        get_rate_distortion(
            &raw mut rate_cost,
            &raw mut recon_error,
            &raw mut pred_error,
            src_diff,
            coeff,
            qcoeff,
            dqcoeff,
            cm,
            x,
            ref_frame_ptr_1.as_mut_ptr(),
            rec_buffer_pool.as_mut_ptr(),
            rec_stride_pool.as_ptr(),
            tx_size,
            best_mode,
            mi_row,
            mi_col,
            use_y_only_rate_distortion,
            0 as core::ffi::c_int,
            0 as *mut TplTxfmStats,
        );
        (*tpl_stats).srcrf_rate = rate_cost as int32_t;
    }
    best_intra_cost = if best_intra_cost > 1 as int32_t {
        best_intra_cost
    } else {
        1 as int32_t
    };
    best_inter_cost = if best_intra_cost < best_inter_cost {
        best_intra_cost
    } else {
        best_inter_cost
    };
    (*tpl_stats).inter_cost = best_inter_cost;
    (*tpl_stats).intra_cost = best_intra_cost;
    (*tpl_stats).srcrf_dist = recon_error << TPL_DEP_COST_SCALE_LOG2;
    (*tpl_stats).srcrf_sse = pred_error << TPL_DEP_COST_SCALE_LOG2;
    let mut ref_frame_ptr_2: [*const YV12_BUFFER_CONFIG; 2] = [0
        as *const YV12_BUFFER_CONFIG; 2];
    if best_mode as core::ffi::c_int == NEW_NEWMV as core::ffi::c_int {
        ref_frame_ptr_2[0 as core::ffi::c_int as usize] = (*tpl_data)
            .ref_frame[comp_ref_frames[best_cmp_rf_idx
            as usize][0 as core::ffi::c_int as usize] as usize];
        ref_frame_ptr_2[1 as core::ffi::c_int as usize] = (*tpl_data)
            .src_ref_frame[comp_ref_frames[best_cmp_rf_idx
            as usize][1 as core::ffi::c_int as usize] as usize];
        get_rate_distortion(
            &raw mut rate_cost,
            &raw mut recon_error,
            &raw mut pred_error,
            src_diff,
            coeff,
            qcoeff,
            dqcoeff,
            cm,
            x,
            ref_frame_ptr_2.as_mut_ptr(),
            rec_buffer_pool.as_mut_ptr(),
            rec_stride_pool.as_ptr(),
            tx_size,
            best_mode,
            mi_row,
            mi_col,
            use_y_only_rate_distortion,
            0 as core::ffi::c_int,
            0 as *mut TplTxfmStats,
        );
        (*tpl_stats).cmp_recrf_dist[0 as core::ffi::c_int as usize] = recon_error
            << TPL_DEP_COST_SCALE_LOG2;
        (*tpl_stats).cmp_recrf_rate[0 as core::ffi::c_int as usize] = rate_cost
            as int32_t;
        rate_cost = 0 as core::ffi::c_int;
        ref_frame_ptr_2[0 as core::ffi::c_int as usize] = (*tpl_data)
            .src_ref_frame[comp_ref_frames[best_cmp_rf_idx
            as usize][0 as core::ffi::c_int as usize] as usize];
        ref_frame_ptr_2[1 as core::ffi::c_int as usize] = (*tpl_data)
            .ref_frame[comp_ref_frames[best_cmp_rf_idx
            as usize][1 as core::ffi::c_int as usize] as usize];
        get_rate_distortion(
            &raw mut rate_cost,
            &raw mut recon_error,
            &raw mut pred_error,
            src_diff,
            coeff,
            qcoeff,
            dqcoeff,
            cm,
            x,
            ref_frame_ptr_2.as_mut_ptr(),
            rec_buffer_pool.as_mut_ptr(),
            rec_stride_pool.as_ptr(),
            tx_size,
            best_mode,
            mi_row,
            mi_col,
            use_y_only_rate_distortion,
            0 as core::ffi::c_int,
            0 as *mut TplTxfmStats,
        );
        (*tpl_stats).cmp_recrf_dist[1 as core::ffi::c_int as usize] = recon_error
            << TPL_DEP_COST_SCALE_LOG2;
        (*tpl_stats).cmp_recrf_rate[1 as core::ffi::c_int as usize] = rate_cost
            as int32_t;
    }
    rate_cost = 0 as core::ffi::c_int;
    if best_mode as core::ffi::c_int == D203_PRED as core::ffi::c_int
        && (*xd).left_available as core::ffi::c_int != 0
        && mi_row + tx_size_high_unit[tx_size as usize] < (*xd).tile.mi_row_end
    {
        let num_planes: core::ffi::c_int = if use_y_only_rate_distortion != 0 {
            1 as core::ffi::c_int
        } else {
            av1_num_planes(cm) as core::ffi::c_int
        };
        let mut plane_1: core::ffi::c_int = 1 as core::ffi::c_int;
        while plane_1 < num_planes {
            let mut pd_0: *mut macroblockd_plane = &raw mut *((*xd).plane)
                .as_mut_ptr()
                .offset(plane_1 as isize) as *mut macroblockd_plane;
            let mut dst_mb_offset_uv: core::ffi::c_int = (mi_row * MI_SIZE
                >> (*pd_0).subsampling_y) * rec_stride_pool[plane_1 as usize]
                + (mi_col * MI_SIZE >> (*pd_0).subsampling_x);
            let mut dst_uv_buffer: *mut uint8_t = (rec_buffer_pool[plane_1 as usize])
                .offset(dst_mb_offset_uv as isize);
            let mut dst_uv_buffer_stride: core::ffi::c_int = rec_stride_pool[plane_1
                as usize];
            let mut bh_uv: core::ffi::c_int = bh >> (*pd_0).subsampling_y;
            if is_cur_buf_hbd(xd) != 0 {
                let mut dst_uv: *mut uint16_t = ((dst_uv_buffer as uintptr_t)
                    << 1 as core::ffi::c_int) as *mut uint16_t;
                let mut i_2: core::ffi::c_int = 0 as core::ffi::c_int;
                while i_2 < bh_uv {
                    *dst_uv
                        .offset(
                            ((bh_uv + i_2) * dst_uv_buffer_stride
                                - 1 as core::ffi::c_int) as isize,
                        ) = *dst_uv
                        .offset(
                            ((bh_uv - 1 as core::ffi::c_int) * dst_uv_buffer_stride
                                - 1 as core::ffi::c_int) as isize,
                        );
                    i_2 += 1;
                }
            } else {
                let mut i_3: core::ffi::c_int = 0 as core::ffi::c_int;
                while i_3 < bh_uv {
                    *dst_uv_buffer
                        .offset(
                            ((bh_uv + i_3) * dst_uv_buffer_stride
                                - 1 as core::ffi::c_int) as isize,
                        ) = *dst_uv_buffer
                        .offset(
                            ((bh_uv - 1 as core::ffi::c_int) * dst_uv_buffer_stride
                                - 1 as core::ffi::c_int) as isize,
                        );
                    i_3 += 1;
                }
            }
            plane_1 += 1;
        }
    }
    ref_frame_ptr_2[0 as core::ffi::c_int as usize] = if best_mode as core::ffi::c_int
        == NEW_NEWMV as core::ffi::c_int
    {
        (*tpl_data)
            .ref_frame[comp_ref_frames[best_cmp_rf_idx
            as usize][0 as core::ffi::c_int as usize] as usize]
    } else if best_rf_idx >= 0 as core::ffi::c_int {
        (*tpl_data).ref_frame[best_rf_idx as usize]
    } else {
        0 as *const YV12_BUFFER_CONFIG
    };
    ref_frame_ptr_2[1 as core::ffi::c_int as usize] = if best_mode as core::ffi::c_int
        == NEW_NEWMV as core::ffi::c_int
    {
        (*tpl_data)
            .ref_frame[comp_ref_frames[best_cmp_rf_idx
            as usize][1 as core::ffi::c_int as usize] as usize]
    } else {
        0 as *const YV12_BUFFER_CONFIG
    };
    get_rate_distortion(
        &raw mut rate_cost,
        &raw mut recon_error,
        &raw mut pred_error,
        src_diff,
        coeff,
        qcoeff,
        dqcoeff,
        cm,
        x,
        ref_frame_ptr_2.as_mut_ptr(),
        rec_buffer_pool.as_mut_ptr(),
        rec_stride_pool.as_ptr(),
        tx_size,
        best_mode,
        mi_row,
        mi_col,
        use_y_only_rate_distortion,
        1 as core::ffi::c_int,
        tpl_txfm_stats,
    );
    (*tpl_stats).recrf_dist = recon_error << TPL_DEP_COST_SCALE_LOG2;
    (*tpl_stats).recrf_sse = pred_error << TPL_DEP_COST_SCALE_LOG2;
    (*tpl_stats).recrf_rate = rate_cost as int32_t;
    if is_inter_mode(best_mode) == 0 {
        (*tpl_stats).srcrf_dist = recon_error << TPL_DEP_COST_SCALE_LOG2;
        (*tpl_stats).srcrf_rate = rate_cost as int32_t;
        (*tpl_stats).srcrf_sse = pred_error << TPL_DEP_COST_SCALE_LOG2;
    }
    (*tpl_stats).recrf_dist = if (*tpl_stats).srcrf_dist > (*tpl_stats).recrf_dist {
        (*tpl_stats).srcrf_dist
    } else {
        (*tpl_stats).recrf_dist
    };
    (*tpl_stats).recrf_rate = if (*tpl_stats).srcrf_rate > (*tpl_stats).recrf_rate {
        (*tpl_stats).srcrf_rate
    } else {
        (*tpl_stats).recrf_rate
    };
    if best_mode as core::ffi::c_int == NEWMV as core::ffi::c_int {
        (*tpl_stats).mv[best_rf_idx as usize] = best_mv[0 as core::ffi::c_int as usize];
        (*tpl_stats).ref_frame_index[0 as core::ffi::c_int as usize] = best_rf_idx
            as int8_t;
        (*tpl_stats).ref_frame_index[1 as core::ffi::c_int as usize] = NONE_FRAME
            as core::ffi::c_int as int8_t;
    } else if best_mode as core::ffi::c_int == NEW_NEWMV as core::ffi::c_int {
        (*tpl_stats).cmp_recrf_dist[0 as core::ffi::c_int as usize] = if (*tpl_stats)
            .srcrf_dist > (*tpl_stats).cmp_recrf_dist[0 as core::ffi::c_int as usize]
        {
            (*tpl_stats).srcrf_dist
        } else {
            (*tpl_stats).cmp_recrf_dist[0 as core::ffi::c_int as usize]
        };
        (*tpl_stats).cmp_recrf_rate[0 as core::ffi::c_int as usize] = if (*tpl_stats)
            .srcrf_rate > (*tpl_stats).cmp_recrf_rate[0 as core::ffi::c_int as usize]
        {
            (*tpl_stats).srcrf_rate
        } else {
            (*tpl_stats).cmp_recrf_rate[0 as core::ffi::c_int as usize]
        };
        (*tpl_stats).cmp_recrf_dist[0 as core::ffi::c_int as usize] = if (*tpl_stats)
            .recrf_dist < (*tpl_stats).cmp_recrf_dist[0 as core::ffi::c_int as usize]
        {
            (*tpl_stats).recrf_dist
        } else {
            (*tpl_stats).cmp_recrf_dist[0 as core::ffi::c_int as usize]
        };
        (*tpl_stats).cmp_recrf_rate[0 as core::ffi::c_int as usize] = if (*tpl_stats)
            .recrf_rate < (*tpl_stats).cmp_recrf_rate[0 as core::ffi::c_int as usize]
        {
            (*tpl_stats).recrf_rate
        } else {
            (*tpl_stats).cmp_recrf_rate[0 as core::ffi::c_int as usize]
        };
        (*tpl_stats).cmp_recrf_dist[1 as core::ffi::c_int as usize] = if (*tpl_stats)
            .srcrf_dist > (*tpl_stats).cmp_recrf_dist[1 as core::ffi::c_int as usize]
        {
            (*tpl_stats).srcrf_dist
        } else {
            (*tpl_stats).cmp_recrf_dist[1 as core::ffi::c_int as usize]
        };
        (*tpl_stats).cmp_recrf_rate[1 as core::ffi::c_int as usize] = if (*tpl_stats)
            .srcrf_rate > (*tpl_stats).cmp_recrf_rate[1 as core::ffi::c_int as usize]
        {
            (*tpl_stats).srcrf_rate
        } else {
            (*tpl_stats).cmp_recrf_rate[1 as core::ffi::c_int as usize]
        };
        (*tpl_stats).cmp_recrf_dist[1 as core::ffi::c_int as usize] = if (*tpl_stats)
            .recrf_dist < (*tpl_stats).cmp_recrf_dist[1 as core::ffi::c_int as usize]
        {
            (*tpl_stats).recrf_dist
        } else {
            (*tpl_stats).cmp_recrf_dist[1 as core::ffi::c_int as usize]
        };
        (*tpl_stats).cmp_recrf_rate[1 as core::ffi::c_int as usize] = if (*tpl_stats)
            .recrf_rate < (*tpl_stats).cmp_recrf_rate[1 as core::ffi::c_int as usize]
        {
            (*tpl_stats).recrf_rate
        } else {
            (*tpl_stats).cmp_recrf_rate[1 as core::ffi::c_int as usize]
        };
        (*tpl_stats).ref_frame_index[0 as core::ffi::c_int as usize] = comp_ref_frames[best_cmp_rf_idx
            as usize][0 as core::ffi::c_int as usize] as int8_t;
        (*tpl_stats).ref_frame_index[1 as core::ffi::c_int as usize] = comp_ref_frames[best_cmp_rf_idx
            as usize][1 as core::ffi::c_int as usize] as int8_t;
        (*tpl_stats)
            .mv[(*tpl_stats).ref_frame_index[0 as core::ffi::c_int as usize] as usize] = best_mv[0
            as core::ffi::c_int as usize];
        (*tpl_stats)
            .mv[(*tpl_stats).ref_frame_index[1 as core::ffi::c_int as usize] as usize] = best_mv[1
            as core::ffi::c_int as usize];
    }
    let mut idy: core::ffi::c_int = 0 as core::ffi::c_int;
    while idy < mi_height {
        let mut idx_0: core::ffi::c_int = 0 as core::ffi::c_int;
        while idx_0 < mi_width {
            if ((*xd).mb_to_right_edge >> 3 as core::ffi::c_int + MI_SIZE_LOG2)
                + mi_width > idx_0
                && ((*xd).mb_to_bottom_edge >> 3 as core::ffi::c_int + MI_SIZE_LOG2)
                    + mi_height > idy
            {
                let fresh9 = &raw mut *((*xd).mi)
                    .offset((idx_0 + idy * (*cm).mi_params.mi_stride) as isize);
                *fresh9 = *((*xd).mi).offset(0 as core::ffi::c_int as isize);
            }
            idx_0 += 1;
        }
        idy += 1;
    }
}
unsafe extern "C-unwind" fn round_floor(
    mut ref_pos: core::ffi::c_int,
    mut bsize_pix: core::ffi::c_int,
) -> core::ffi::c_int {
    let mut round: core::ffi::c_int = 0;
    if ref_pos < 0 as core::ffi::c_int {
        round = -(1 as core::ffi::c_int
            + (-ref_pos - 1 as core::ffi::c_int) / bsize_pix);
    } else {
        round = ref_pos / bsize_pix;
    }
    return round;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_get_overlap_area")]
pub unsafe extern "C-unwind" fn av1_get_overlap_area(
    mut row_a: core::ffi::c_int,
    mut col_a: core::ffi::c_int,
    mut row_b: core::ffi::c_int,
    mut col_b: core::ffi::c_int,
    mut width: core::ffi::c_int,
    mut height: core::ffi::c_int,
) -> core::ffi::c_int {
    let mut min_row: core::ffi::c_int = if row_a > row_b { row_a } else { row_b };
    let mut max_row: core::ffi::c_int = if row_a + height < row_b + height {
        row_a + height
    } else {
        row_b + height
    };
    let mut min_col: core::ffi::c_int = if col_a > col_b { col_a } else { col_b };
    let mut max_col: core::ffi::c_int = if col_a + width < col_b + width {
        col_a + width
    } else {
        col_b + width
    };
    if min_row < max_row && min_col < max_col {
        return (max_row - min_row) * (max_col - min_col);
    }
    return 0 as core::ffi::c_int;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_tpl_ptr_pos")]
pub unsafe extern "C-unwind" fn av1_tpl_ptr_pos(
    mut mi_row: core::ffi::c_int,
    mut mi_col: core::ffi::c_int,
    mut stride: core::ffi::c_int,
    mut right_shift: uint8_t,
) -> core::ffi::c_int {
    return (mi_row >> right_shift as core::ffi::c_int) * stride
        + (mi_col >> right_shift as core::ffi::c_int);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_delta_rate_cost")]
pub unsafe extern "C-unwind" fn av1_delta_rate_cost(
    mut delta_rate: int64_t,
    mut recrf_dist: int64_t,
    mut srcrf_dist: int64_t,
    mut pix_num: core::ffi::c_int,
) -> int64_t {
    let mut beta: core::ffi::c_double = srcrf_dist as core::ffi::c_double
        / recrf_dist as core::ffi::c_double;
    let mut rate_cost: int64_t = delta_rate;
    if srcrf_dist <= 128 as int64_t {
        return rate_cost;
    }
    let mut dr: core::ffi::c_double = (delta_rate
        >> TPL_DEP_COST_SCALE_LOG2 + AV1_PROB_COST_SHIFT) as core::ffi::c_double
        / pix_num as core::ffi::c_double;
    let mut log_den: core::ffi::c_double = log(beta) / log(2.0f64) + 2.0f64 * dr;
    if log_den > log(10.0f64) / log(2.0f64) {
        rate_cost = (log(1.0f64 / beta) * pix_num as core::ffi::c_double / log(2.0f64)
            / 2.0f64) as int64_t;
        rate_cost <<= TPL_DEP_COST_SCALE_LOG2 + AV1_PROB_COST_SHIFT;
        return rate_cost;
    }
    let mut num: core::ffi::c_double = pow(2.0f64, log_den);
    let mut den: core::ffi::c_double = num * beta
        + (1 as core::ffi::c_int as core::ffi::c_double - beta) * beta;
    rate_cost = (pix_num as core::ffi::c_double * log(num / den) / log(2.0f64) / 2.0f64)
        as int64_t;
    rate_cost <<= TPL_DEP_COST_SCALE_LOG2 + AV1_PROB_COST_SHIFT;
    return rate_cost;
}
#[inline]
unsafe extern "C-unwind" fn tpl_model_update_b(
    tpl_data: *mut TplParams,
    mut mi_row: core::ffi::c_int,
    mut mi_col: core::ffi::c_int,
    bsize: BLOCK_SIZE,
    mut frame_idx: core::ffi::c_int,
    mut ref_0: core::ffi::c_int,
) {
    let mut tpl_frame_ptr: *mut TplDepFrame = &raw mut *((*tpl_data).tpl_frame)
        .offset(frame_idx as isize) as *mut TplDepFrame;
    let mut tpl_ptr: *mut TplDepStats = (*tpl_frame_ptr).tpl_stats_ptr;
    let mut tpl_frame: *mut TplDepFrame = (*tpl_data).tpl_frame;
    let block_mis_log2: uint8_t = (*tpl_data).tpl_stats_block_mis_log2;
    let mut tpl_stats_ptr: *mut TplDepStats = &raw mut *tpl_ptr
        .offset(
            (av1_tpl_ptr_pos
                as unsafe extern "C-unwind" fn(
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    uint8_t,
                ) -> core::ffi::c_int)(
                mi_row,
                mi_col,
                (*tpl_frame).stride,
                block_mis_log2,
            ) as isize,
        ) as *mut TplDepStats;
    let mut is_compound: core::ffi::c_int = ((*tpl_stats_ptr)
        .ref_frame_index[1 as core::ffi::c_int as usize] as core::ffi::c_int
        >= 0 as core::ffi::c_int) as core::ffi::c_int;
    if ((*tpl_stats_ptr).ref_frame_index[ref_0 as usize] as core::ffi::c_int)
        < 0 as core::ffi::c_int
    {
        return;
    }
    let ref_frame_index: core::ffi::c_int = (*tpl_stats_ptr)
        .ref_frame_index[ref_0 as usize] as core::ffi::c_int;
    let mut ref_tpl_frame: *mut TplDepFrame = &raw mut *tpl_frame
        .offset(
            *((*tpl_frame.offset(frame_idx as isize)).ref_map_index)
                .as_mut_ptr()
                .offset(ref_frame_index as isize) as isize,
        ) as *mut TplDepFrame;
    let mut ref_stats_ptr: *mut TplDepStats = (*ref_tpl_frame).tpl_stats_ptr;
    if (*tpl_frame.offset(frame_idx as isize)).ref_map_index[ref_frame_index as usize]
        < 0 as core::ffi::c_int
    {
        return;
    }
    let full_mv: FULLPEL_MV = get_fullmv_from_mv(
        &raw mut (*((*tpl_stats_ptr).mv).as_mut_ptr().offset(ref_frame_index as isize)).as_mv,
    ) as FULLPEL_MV;
    let ref_pos_row: core::ffi::c_int = mi_row * MI_SIZE
        + full_mv.row as core::ffi::c_int;
    let ref_pos_col: core::ffi::c_int = mi_col * MI_SIZE
        + full_mv.col as core::ffi::c_int;
    let bw: core::ffi::c_int = (4 as core::ffi::c_int)
        << mi_size_wide_log2[bsize as usize] as core::ffi::c_int;
    let bh: core::ffi::c_int = (4 as core::ffi::c_int)
        << mi_size_high_log2[bsize as usize] as core::ffi::c_int;
    let mi_height: core::ffi::c_int = mi_size_high[bsize as usize] as core::ffi::c_int;
    let mi_width: core::ffi::c_int = mi_size_wide[bsize as usize] as core::ffi::c_int;
    let pix_num: core::ffi::c_int = bw * bh;
    let mut grid_pos_row_base: core::ffi::c_int = round_floor(ref_pos_row, bh) * bh;
    let mut grid_pos_col_base: core::ffi::c_int = round_floor(ref_pos_col, bw) * bw;
    let mut block: core::ffi::c_int = 0;
    let mut srcrf_dist: int64_t = if is_compound != 0 {
        (*tpl_stats_ptr).cmp_recrf_dist[(ref_0 == 0) as core::ffi::c_int as usize]
    } else {
        (*tpl_stats_ptr).srcrf_dist
    };
    let mut srcrf_rate: int64_t = (if is_compound != 0 {
        (*tpl_stats_ptr).cmp_recrf_rate[(ref_0 == 0) as core::ffi::c_int as usize]
            << TPL_DEP_COST_SCALE_LOG2
    } else {
        (*tpl_stats_ptr).srcrf_rate << TPL_DEP_COST_SCALE_LOG2
    }) as int64_t;
    let mut cur_dep_dist: int64_t = (*tpl_stats_ptr).recrf_dist - srcrf_dist;
    let mut mc_dep_dist: int64_t = ((*tpl_stats_ptr).mc_dep_dist as core::ffi::c_double
        * (((*tpl_stats_ptr).recrf_dist - srcrf_dist) as core::ffi::c_double
            / (*tpl_stats_ptr).recrf_dist as core::ffi::c_double)) as int64_t;
    let mut delta_rate: int64_t = ((*tpl_stats_ptr).recrf_rate
        << TPL_DEP_COST_SCALE_LOG2) as int64_t - srcrf_rate;
    let mut mc_dep_rate: int64_t = av1_delta_rate_cost(
        (*tpl_stats_ptr).mc_dep_rate,
        (*tpl_stats_ptr).recrf_dist,
        srcrf_dist,
        pix_num,
    );
    block = 0 as core::ffi::c_int;
    while block < 4 as core::ffi::c_int {
        let mut grid_pos_row: core::ffi::c_int = grid_pos_row_base
            + bh * (block >> 1 as core::ffi::c_int);
        let mut grid_pos_col: core::ffi::c_int = grid_pos_col_base
            + bw * (block & 0x1 as core::ffi::c_int);
        if grid_pos_row >= 0 as core::ffi::c_int
            && grid_pos_row < (*ref_tpl_frame).mi_rows * MI_SIZE
            && grid_pos_col >= 0 as core::ffi::c_int
            && grid_pos_col < (*ref_tpl_frame).mi_cols * MI_SIZE
        {
            let mut overlap_area: core::ffi::c_int = av1_get_overlap_area(
                grid_pos_row,
                grid_pos_col,
                ref_pos_row,
                ref_pos_col,
                bw,
                bh,
            );
            let mut ref_mi_row: core::ffi::c_int = round_floor(grid_pos_row, bh)
                * mi_height;
            let mut ref_mi_col: core::ffi::c_int = round_floor(grid_pos_col, bw)
                * mi_width;
            if cfg!(debug_assertions) as core::ffi::c_int != 0
                && !((1 as core::ffi::c_int) << block_mis_log2 as core::ffi::c_int
                    == mi_height)
            {
                crate::platform::ferrisma_assert_fail(
                    b"(1 << block_mis_log2) == mi_height\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1297 as core::ffi::c_uint,
                    (::core::mem::transmute::<
                        [u8; 19],
                        [core::ffi::c_char; 19],
                    >(*b"tpl_model_update_b\0"))
                        .as_ptr(),
                );
            } else {};
            if cfg!(debug_assertions) as core::ffi::c_int != 0
                && !((1 as core::ffi::c_int) << block_mis_log2 as core::ffi::c_int
                    == mi_width)
            {
                crate::platform::ferrisma_assert_fail(
                    b"(1 << block_mis_log2) == mi_width\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1298 as core::ffi::c_uint,
                    (::core::mem::transmute::<
                        [u8; 19],
                        [core::ffi::c_char; 19],
                    >(*b"tpl_model_update_b\0"))
                        .as_ptr(),
                );
            } else {};
            let mut des_stats: *mut TplDepStats = &raw mut *ref_stats_ptr
                .offset(
                    (av1_tpl_ptr_pos
                        as unsafe extern "C-unwind" fn(
                            core::ffi::c_int,
                            core::ffi::c_int,
                            core::ffi::c_int,
                            uint8_t,
                        ) -> core::ffi::c_int)(
                        ref_mi_row,
                        ref_mi_col,
                        (*ref_tpl_frame).stride,
                        block_mis_log2,
                    ) as isize,
                ) as *mut TplDepStats;
            (*des_stats).mc_dep_dist
                += (cur_dep_dist + mc_dep_dist) * overlap_area as int64_t
                    / pix_num as int64_t;
            (*des_stats).mc_dep_rate
                += (delta_rate + mc_dep_rate) * overlap_area as int64_t
                    / pix_num as int64_t;
        }
        block += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn tpl_model_update(
    tpl_data: *mut TplParams,
    mut mi_row: core::ffi::c_int,
    mut mi_col: core::ffi::c_int,
    mut frame_idx: core::ffi::c_int,
) {
    let tpl_stats_block_size: BLOCK_SIZE = convert_length_to_bsize(
        MI_SIZE << (*tpl_data).tpl_stats_block_mis_log2 as core::ffi::c_int,
    ) as BLOCK_SIZE;
    tpl_model_update_b(
        tpl_data,
        mi_row,
        mi_col,
        tpl_stats_block_size,
        frame_idx,
        0 as core::ffi::c_int,
    );
    tpl_model_update_b(
        tpl_data,
        mi_row,
        mi_col,
        tpl_stats_block_size,
        frame_idx,
        1 as core::ffi::c_int,
    );
}
#[inline]
unsafe extern "C-unwind" fn tpl_model_store(
    mut tpl_stats_ptr: *mut TplDepStats,
    mut mi_row: core::ffi::c_int,
    mut mi_col: core::ffi::c_int,
    mut stride: core::ffi::c_int,
    mut src_stats: *const TplDepStats,
    mut block_mis_log2: uint8_t,
) {
    let mut index: core::ffi::c_int = av1_tpl_ptr_pos(
        mi_row,
        mi_col,
        stride,
        block_mis_log2,
    );
    let mut tpl_ptr: *mut TplDepStats = &raw mut *tpl_stats_ptr.offset(index as isize)
        as *mut TplDepStats;
    *tpl_ptr = *src_stats;
    (*tpl_ptr).intra_cost = if 1 as int32_t > (*tpl_ptr).intra_cost {
        1 as int32_t
    } else {
        (*tpl_ptr).intra_cost
    };
    (*tpl_ptr).inter_cost = if 1 as int32_t > (*tpl_ptr).inter_cost {
        1 as int32_t
    } else {
        (*tpl_ptr).inter_cost
    };
    (*tpl_ptr).srcrf_dist = if 1 as int64_t > (*tpl_ptr).srcrf_dist {
        1 as int64_t
    } else {
        (*tpl_ptr).srcrf_dist
    };
    (*tpl_ptr).srcrf_sse = if 1 as int64_t > (*tpl_ptr).srcrf_sse {
        1 as int64_t
    } else {
        (*tpl_ptr).srcrf_sse
    };
    (*tpl_ptr).recrf_dist = if 1 as int64_t > (*tpl_ptr).recrf_dist {
        1 as int64_t
    } else {
        (*tpl_ptr).recrf_dist
    };
    (*tpl_ptr).srcrf_rate = if 1 as int32_t > (*tpl_ptr).srcrf_rate {
        1 as int32_t
    } else {
        (*tpl_ptr).srcrf_rate
    };
    (*tpl_ptr).recrf_rate = if 1 as int32_t > (*tpl_ptr).recrf_rate {
        1 as int32_t
    } else {
        (*tpl_ptr).recrf_rate
    };
    (*tpl_ptr).cmp_recrf_dist[0 as core::ffi::c_int as usize] = if 1 as int64_t
        > (*tpl_ptr).cmp_recrf_dist[0 as core::ffi::c_int as usize]
    {
        1 as int64_t
    } else {
        (*tpl_ptr).cmp_recrf_dist[0 as core::ffi::c_int as usize]
    };
    (*tpl_ptr).cmp_recrf_dist[1 as core::ffi::c_int as usize] = if 1 as int64_t
        > (*tpl_ptr).cmp_recrf_dist[1 as core::ffi::c_int as usize]
    {
        1 as int64_t
    } else {
        (*tpl_ptr).cmp_recrf_dist[1 as core::ffi::c_int as usize]
    };
    (*tpl_ptr).cmp_recrf_rate[0 as core::ffi::c_int as usize] = if 1 as int32_t
        > (*tpl_ptr).cmp_recrf_rate[0 as core::ffi::c_int as usize]
    {
        1 as int32_t
    } else {
        (*tpl_ptr).cmp_recrf_rate[0 as core::ffi::c_int as usize]
    };
    (*tpl_ptr).cmp_recrf_rate[1 as core::ffi::c_int as usize] = if 1 as int32_t
        > (*tpl_ptr).cmp_recrf_rate[1 as core::ffi::c_int as usize]
    {
        1 as int32_t
    } else {
        (*tpl_ptr).cmp_recrf_rate[1 as core::ffi::c_int as usize]
    };
}
#[inline]
unsafe extern "C-unwind" fn tpl_reset_src_ref_frames(mut tpl_data: *mut TplParams) {
    let mut i: core::ffi::c_int = 0 as core::ffi::c_int;
    while i < INTER_REFS_PER_FRAME as core::ffi::c_int {
        (*tpl_data).ref_frame[i as usize] = 0 as *const YV12_BUFFER_CONFIG;
        (*tpl_data).src_ref_frame[i as usize] = 0 as *const YV12_BUFFER_CONFIG;
        i += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn get_gop_length(mut gf_group: *const GF_GROUP) -> core::ffi::c_int {
    let mut gop_length: core::ffi::c_int = if (*gf_group).size
        < 2 as core::ffi::c_int * 48 as core::ffi::c_int - 1 as core::ffi::c_int
    {
        (*gf_group).size
    } else {
        2 as core::ffi::c_int * 48 as core::ffi::c_int - 1 as core::ffi::c_int
    };
    return gop_length;
}
#[inline]
unsafe extern "C-unwind" fn init_mc_flow_dispenser(
    mut cpi: *mut AV1_COMP,
    mut frame_idx: core::ffi::c_int,
    mut pframe_qindex: core::ffi::c_int,
) {
    let tpl_data: *mut TplParams = &raw mut (*(*cpi).ppi).tpl_data;
    let mut tpl_frame: *mut TplDepFrame = &raw mut *((*tpl_data).tpl_frame)
        .offset(frame_idx as isize) as *mut TplDepFrame;
    let mut this_frame: *const YV12_BUFFER_CONFIG = (*tpl_frame).gf_picture;
    let mut ref_frames_ordered: [*const YV12_BUFFER_CONFIG; 7] = [0
        as *const YV12_BUFFER_CONFIG; 7];
    let mut ref_frame_display_indices: [uint32_t; 7] = [0; 7];
    let mut gf_group: *const GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let mut tpl_sf: *mut TPL_SPEED_FEATURES = &raw mut (*cpi).sf.tpl_sf;
    let mut ref_pruning_enabled: core::ffi::c_int = is_frame_eligible_for_ref_pruning(
        gf_group,
        (*cpi).sf.inter_sf.selective_ref_frame,
        (*tpl_sf).prune_ref_frames_in_tpl,
        frame_idx,
    );
    let mut gop_length: core::ffi::c_int = get_gop_length(gf_group);
    let mut ref_frame_flags: core::ffi::c_int = 0;
    let mut cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mut rdmult: core::ffi::c_int = 0;
    let mut idx: core::ffi::c_int = 0;
    let mut td: *mut ThreadData = &raw mut (*cpi).td;
    let mut x: *mut MACROBLOCK = &raw mut (*td).mb;
    let mut xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mut tpl_txfm_stats: *mut TplTxfmStats = &raw mut (*td).tpl_txfm_stats;
    (*tpl_data).frame_idx = frame_idx;
    tpl_reset_src_ref_frames(tpl_data);
    av1_tile_init(&raw mut (*xd).tile, cm, 0 as core::ffi::c_int, 0 as core::ffi::c_int);
    let boost_index: core::ffi::c_int = if (15 as core::ffi::c_int)
        < (*(*cpi).ppi).p_rc.gfu_boost / 100 as core::ffi::c_int
    {
        15 as core::ffi::c_int
    } else {
        (*(*cpi).ppi).p_rc.gfu_boost / 100 as core::ffi::c_int
    };
    let layer_depth: core::ffi::c_int = if (*gf_group)
        .layer_depth[(*cpi).gf_frame_index as usize] < 6 as core::ffi::c_int
    {
        (*gf_group).layer_depth[(*cpi).gf_frame_index as usize]
    } else {
        6 as core::ffi::c_int
    };
    let frame_type: FRAME_TYPE = (*cm).current_frame.frame_type;
    av1_setup_scale_factors_for_frame(
        &raw mut (*tpl_data).sf,
        (*this_frame).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
        (*this_frame).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
        (*this_frame).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
        (*this_frame).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
    );
    (*xd).cur_buf = this_frame;
    idx = 0 as core::ffi::c_int;
    while idx < INTER_REFS_PER_FRAME as core::ffi::c_int {
        let mut tpl_ref_frame: *mut TplDepFrame = &raw mut *((*tpl_data).tpl_frame)
            .offset(
                *((*tpl_frame).ref_map_index).as_mut_ptr().offset(idx as isize) as isize,
            ) as *mut TplDepFrame;
        (*tpl_data).ref_frame[idx as usize] = (*tpl_ref_frame).rec_picture;
        (*tpl_data).src_ref_frame[idx as usize] = (*tpl_ref_frame).gf_picture;
        ref_frame_display_indices[idx as usize] = (*tpl_ref_frame).frame_display_index;
        idx += 1;
    }
    let mut i: core::ffi::c_int = 0 as core::ffi::c_int;
    while i < INTER_REFS_PER_FRAME as core::ffi::c_int {
        ref_frames_ordered[i as usize] = (*tpl_data)
            .ref_frame[(ref_frame_priority_order[i as usize] as core::ffi::c_int
            - 1 as core::ffi::c_int) as usize];
        i += 1;
    }
    ref_frame_flags = get_ref_frame_flags(
        &raw mut (*cpi).sf,
        is_one_pass_rt_params(cpi),
        ref_frames_ordered.as_mut_ptr(),
        (*cpi).ext_flags.ref_frame_flags,
    );
    enforce_max_ref_frames(
        cpi,
        &raw mut ref_frame_flags,
        ref_frame_display_indices.as_mut_ptr(),
        (*tpl_frame).frame_display_index as core::ffi::c_uint,
    );
    idx = 0 as core::ffi::c_int;
    while idx < INTER_REFS_PER_FRAME as core::ffi::c_int {
        if ref_frame_flags & (1 as core::ffi::c_int) << idx == 0 as core::ffi::c_int {
            (*tpl_data).ref_frame[idx as usize] = 0 as *const YV12_BUFFER_CONFIG;
        }
        idx += 1;
    }
    if ref_pruning_enabled != 0 && frame_idx < gop_length {
        idx = 0 as core::ffi::c_int;
        while idx < INTER_REFS_PER_FRAME as core::ffi::c_int {
            let refs: [MV_REFERENCE_FRAME; 2] = [
                (idx + 1 as core::ffi::c_int) as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ];
            if prune_ref_by_selective_ref_frame(
                cpi,
                0 as *const MACROBLOCK,
                refs.as_ptr(),
                ref_frame_display_indices.as_mut_ptr(),
            ) != 0
            {
                (*tpl_data).ref_frame[idx as usize] = 0 as *const YV12_BUFFER_CONFIG;
            }
            idx += 1;
        }
    }
    let mut mbmi: MB_MODE_INFO = MB_MODE_INFO {
        bsize: BLOCK_4X4,
        partition: 0,
        mode: 0,
        uv_mode: 0,
        current_qindex: 0,
        mv: [int_mv { as_int: 0 }; 2],
        ref_frame: [0; 2],
        interp_filters: int_interpfilters { as_int: 0 },
        motion_mode: 0,
        num_proj_ref: 0,
        overlappable_neighbors: 0,
        wm_params: WarpedMotionParams {
            wmmat: [0; 6],
            alpha: 0,
            beta: 0,
            gamma: 0,
            delta: 0,
            wmtype: 0,
            invalid: 0,
        },
        interintra_mode: 0,
        interintra_wedge_index: 0,
        interinter_comp: INTERINTER_COMPOUND_DATA {
            seg_mask: 0 as *mut uint8_t,
            wedge_index: 0,
            wedge_sign: 0,
            mask_type: 0,
            type_0: 0,
        },
        angle_delta: [0; 2],
        filter_intra_mode_info: FILTER_INTRA_MODE_INFO {
            filter_intra_mode: 0,
            use_filter_intra: 0,
        },
        cfl_alpha_signs: 0,
        cfl_alpha_idx: 0,
        palette_mode_info: PALETTE_MODE_INFO {
            palette_colors: [0; 24],
            palette_size: [0; 2],
        },
        skip_txfm: 0,
        tx_size: 0,
        inter_tx_size: [0; 16],
        delta_lf_from_base: 0,
        delta_lf: [0; 4],
        segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength: [0; 2],
        c2rust_padding: [0; 7],
    };
    memset(
        &raw mut mbmi as *mut MB_MODE_INFO as *mut core::ffi::c_void,
        0 as core::ffi::c_int,
        ::core::mem::size_of::<MB_MODE_INFO>() as size_t,
    );
    let mut mbmi_ptr: *mut MB_MODE_INFO = &raw mut mbmi;
    (*xd).mi = &raw mut mbmi_ptr;
    (*xd).block_ref_scale_factors[0 as core::ffi::c_int as usize] = &raw mut (*tpl_data).sf;
    (*xd).block_ref_scale_factors[1 as core::ffi::c_int as usize] = &raw mut (*tpl_data).sf;
    let mut base_qindex: core::ffi::c_int = if (*cpi).use_ducky_encode != 0 {
        (*gf_group).q_val[frame_idx as usize]
    } else {
        pframe_qindex
    };
    rdmult = av1_compute_rd_mult(
        base_qindex,
        (*(*cm).seq_params).bit_depth,
        (*(*cpi).ppi).gf_group.update_type[(*cpi).gf_frame_index as usize],
        layer_depth,
        boost_index,
        frame_type,
        (*cpi).oxcf.q_cfg.use_fixed_qp_offsets,
        is_stat_consumption_stage(cpi),
        (*cpi).oxcf.tune_cfg.tuning,
        (*cpi).oxcf.mode,
    );
    if rdmult < 1 as core::ffi::c_int {
        rdmult = 1 as core::ffi::c_int;
    }
    av1_set_error_per_bit(&raw mut (*x).errorperbit, rdmult);
    av1_set_sad_per_bit(cpi, &raw mut (*x).sadperbit, base_qindex);
    (*tpl_frame).is_valid = 1 as uint8_t;
    (*cm).quant_params.base_qindex = base_qindex;
    av1_frame_init_quantizer(cpi as *mut AV1_COMP);
    let bd_info: BitDepthInfo = get_bit_depth_info(xd) as BitDepthInfo;
    let update_type: FRAME_UPDATE_TYPE = (*gf_group)
        .update_type[(*cpi).gf_frame_index as usize];
    (*tpl_frame).base_rdmult = av1_compute_rd_mult_based_on_qindex(
        bd_info.bit_depth as aom_bit_depth_t,
        update_type,
        base_qindex,
        (*cpi).oxcf.tune_cfg.tuning,
        (*cpi).oxcf.mode,
    ) / 6 as core::ffi::c_int;
    if (*cpi).use_ducky_encode != 0 {
        (*tpl_frame).base_rdmult = (*gf_group).rdmult_val[frame_idx as usize];
    }
    av1_init_tpl_txfm_stats(tpl_txfm_stats);
    if (*tpl_sf).allow_compound_pred != 0 {
        memset(
            &raw mut (*x).mbmi_ext as *mut MB_MODE_INFO_EXT as *mut core::ffi::c_void,
            0 as core::ffi::c_int,
            ::core::mem::size_of::<MB_MODE_INFO_EXT>() as size_t,
        );
    }
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !((*xd).mi == &raw mut mbmi_ptr as *mut *mut MB_MODE_INFO)
    {
        crate::platform::ferrisma_assert_fail(
            b"xd->mi == &mbmi_ptr\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                as *const core::ffi::c_char,
            1478 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 23],
                [core::ffi::c_char; 23],
            >(*b"init_mc_flow_dispenser\0"))
                .as_ptr(),
        );
    } else {};
    (*xd).mi = 0 as *mut *mut MB_MODE_INFO;
    let layer_depth_th: core::ffi::c_int = if (*tpl_sf).use_sad_for_mode_decision
        == 1 as core::ffi::c_int
    {
        5 as core::ffi::c_int
    } else {
        0 as core::ffi::c_int
    };
    (*tpl_frame).use_pred_sad = ((*tpl_sf).use_sad_for_mode_decision != 0
        && (*gf_group).update_type[(*cpi).gf_frame_index as usize] as core::ffi::c_int
            != KF_UPDATE as core::ffi::c_int
        && (*gf_group).layer_depth[frame_idx as usize] >= layer_depth_th)
        as core::ffi::c_int;
}
unsafe extern "C-unwind" fn tpl_store_before_propagation(
    mut cpi: *mut AV1_COMP,
    mut tpl_block_stats: *mut AomTplBlockStats,
    mut src_stats: *mut TplDepStats,
    mut mi_row: core::ffi::c_int,
    mut mi_col: core::ffi::c_int,
) {
    let tpl_data: *mut TplParams = &raw mut (*(*cpi).ppi).tpl_data;
    let mut gf_group: *mut GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    (*tpl_block_stats).row = (mi_row * MI_SIZE) as int16_t;
    (*tpl_block_stats).col = (mi_col * MI_SIZE) as int16_t;
    (*tpl_block_stats).srcrf_sse = (*src_stats).srcrf_sse;
    (*tpl_block_stats).srcrf_dist = (*src_stats).srcrf_dist >> TPL_DEP_COST_SCALE_LOG2;
    (*tpl_block_stats).recrf_sse = (*src_stats).recrf_sse >> TPL_DEP_COST_SCALE_LOG2;
    (*tpl_block_stats).recrf_dist = (*src_stats).recrf_dist >> TPL_DEP_COST_SCALE_LOG2;
    (*tpl_block_stats).intra_sse = (*src_stats).intra_sse >> TPL_DEP_COST_SCALE_LOG2;
    (*tpl_block_stats).intra_dist = (*src_stats).intra_dist >> TPL_DEP_COST_SCALE_LOG2;
    (*tpl_block_stats).cmp_recrf_dist[0 as core::ffi::c_int as usize] = (*src_stats)
        .cmp_recrf_dist[0 as core::ffi::c_int as usize];
    (*tpl_block_stats).cmp_recrf_dist[1 as core::ffi::c_int as usize] = (*src_stats)
        .cmp_recrf_dist[1 as core::ffi::c_int as usize];
    (*tpl_block_stats).mc_dep_rate = (*src_stats).mc_dep_rate;
    (*tpl_block_stats).mc_dep_dist = (*src_stats).mc_dep_dist;
    (*tpl_block_stats).inter_cost = (*src_stats).inter_cost;
    (*tpl_block_stats).intra_cost = (*src_stats).intra_cost;
    (*tpl_block_stats).srcrf_rate = (*src_stats).srcrf_rate;
    (*tpl_block_stats).recrf_rate = (*src_stats).recrf_rate;
    (*tpl_block_stats).intra_rate = (*src_stats).intra_rate;
    (*tpl_block_stats).cmp_recrf_rate[0 as core::ffi::c_int as usize] = (*src_stats)
        .cmp_recrf_rate[0 as core::ffi::c_int as usize];
    (*tpl_block_stats).cmp_recrf_rate[1 as core::ffi::c_int as usize] = (*src_stats)
        .cmp_recrf_rate[1 as core::ffi::c_int as usize];
    let mut ref_0: core::ffi::c_int = 0 as core::ffi::c_int;
    while ref_0 < 2 as core::ffi::c_int {
        let ref_frame_index: core::ffi::c_int = (*src_stats)
            .ref_frame_index[ref_0 as usize] as core::ffi::c_int;
        if ref_frame_index < 0 as core::ffi::c_int {
            (*tpl_block_stats).ref_frame_index[ref_0 as usize] = -(1 as core::ffi::c_int)
                as int8_t;
        } else {
            (*tpl_block_stats).ref_frame_index[ref_0 as usize] = (*gf_group)
                .ref_frame_list[(*tpl_data).frame_idx
                as usize][(LAST_FRAME as core::ffi::c_int + ref_frame_index) as usize];
            let full_mv: FULLPEL_MV = get_fullmv_from_mv(
                &raw mut (*((*src_stats).mv).as_mut_ptr().offset(ref_frame_index as isize))
                    .as_mv,
            ) as FULLPEL_MV;
            (*tpl_block_stats).mv[ref_0 as usize].as_mv.row = full_mv.row;
            (*tpl_block_stats).mv[ref_0 as usize].as_mv.col = full_mv.col;
            (*tpl_block_stats).pred_error[ref_0 as usize] = (*src_stats)
                .pred_error[ref_frame_index as usize];
        }
        ref_0 += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_mc_flow_dispenser_row")]
pub unsafe extern "C-unwind" fn av1_mc_flow_dispenser_row(
    mut cpi: *mut AV1_COMP,
    mut tpl_txfm_stats: *mut TplTxfmStats,
    mut tpl_tmp_buffers: *mut TplBuffers,
    mut x: *mut MACROBLOCK,
    mut mi_row: core::ffi::c_int,
    mut bsize: BLOCK_SIZE,
    mut tx_size: TX_SIZE,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
    let tpl_row_mt: *mut AV1TplRowMultiThreadInfo = &raw mut (*mt_info).tpl_row_mt;
    let mi_params: *const CommonModeInfoParams = &raw mut (*cm).mi_params;
    let mi_width: core::ffi::c_int = mi_size_wide[bsize as usize] as core::ffi::c_int;
    let tpl_data: *mut TplParams = &raw mut (*(*cpi).ppi).tpl_data;
    let mut tpl_frame: *mut TplDepFrame = &raw mut *((*tpl_data).tpl_frame)
        .offset((*tpl_data).frame_idx as isize) as *mut TplDepFrame;
    let mut xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let tplb_cols_in_tile: core::ffi::c_int = (*mi_params).mi_cols
        + ((1 as core::ffi::c_int)
            << mi_size_wide_log2[bsize as usize] as core::ffi::c_int
            >> 1 as core::ffi::c_int)
        >> mi_size_wide_log2[bsize as usize] as core::ffi::c_int;
    let tplb_row: core::ffi::c_int = mi_row
        + ((1 as core::ffi::c_int)
            << mi_size_high_log2[bsize as usize] as core::ffi::c_int
            >> 1 as core::ffi::c_int)
        >> mi_size_high_log2[bsize as usize] as core::ffi::c_int;
    let block_mis_log2: core::ffi::c_int = (*tpl_data).tpl_stats_block_mis_log2
        as core::ffi::c_int;
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(mi_size_high[bsize as usize] as core::ffi::c_int
            == (1 as core::ffi::c_int) << block_mis_log2)
    {
        crate::platform::ferrisma_assert_fail(
            b"mi_size_high[bsize] == (1 << block_mis_log2)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                as *const core::ffi::c_char,
            1559 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 26],
                [core::ffi::c_char; 26],
            >(*b"av1_mc_flow_dispenser_row\0"))
                .as_ptr(),
        );
    } else {};
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(mi_size_wide[bsize as usize] as core::ffi::c_int
            == (1 as core::ffi::c_int) << block_mis_log2)
    {
        crate::platform::ferrisma_assert_fail(
            b"mi_size_wide[bsize] == (1 << block_mis_log2)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                as *const core::ffi::c_char,
            1560 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 26],
                [core::ffi::c_char; 26],
            >(*b"av1_mc_flow_dispenser_row\0"))
                .as_ptr(),
        );
    } else {};
    let use_extrc: core::ffi::c_int = av1_use_tpl_for_extrc(&raw mut (*cpi).ext_ratectrl)
        as core::ffi::c_int;
    let mut tpl_frame_stats_before_propagation: *mut AomTplFrameStats = 0
        as *mut AomTplFrameStats;
    let mut cols: core::ffi::c_int = 0 as core::ffi::c_int;
    if use_extrc != 0 {
        tpl_frame_stats_before_propagation = &raw mut *((*cpi)
            .extrc_tpl_gop_stats
            .frame_stats_list)
            .offset((*tpl_data).frame_idx as isize) as *mut AomTplFrameStats;
        let mi_to_blocks: core::ffi::c_int = (1 as core::ffi::c_int) << block_mis_log2;
        cols = ((*mi_params).mi_cols + mi_to_blocks - 1 as core::ffi::c_int)
            / mi_to_blocks;
    }
    let mut mi_col: core::ffi::c_int = 0 as core::ffi::c_int;
    let mut tplb_col_in_tile: core::ffi::c_int = 0 as core::ffi::c_int;
    while mi_col < (*mi_params).mi_cols {
        (Some(((*tpl_row_mt).sync_read_ptr).expect("non-null function pointer")))
            .expect(
                "non-null function pointer",
            )(&raw mut (*tpl_data).tpl_mt_sync, tplb_row, tplb_col_in_tile);
        if (*mt_info).num_workers > 1 as core::ffi::c_int {
            pthread_mutex_lock((*tpl_row_mt).mutex_);
            let tpl_mt_exit: bool = (*tpl_row_mt).tpl_mt_exit;
            pthread_mutex_unlock((*tpl_row_mt).mutex_);
            if tpl_mt_exit {
                return;
            }
        }
        let mut tpl_stats: TplDepStats = TplDepStats {
            srcrf_sse: 0,
            srcrf_dist: 0,
            recrf_sse: 0,
            recrf_dist: 0,
            intra_sse: 0,
            intra_dist: 0,
            cmp_recrf_dist: [0; 2],
            mc_dep_rate: 0,
            mc_dep_dist: 0,
            pred_error: [0; 7],
            intra_cost: 0,
            inter_cost: 0,
            srcrf_rate: 0,
            recrf_rate: 0,
            intra_rate: 0,
            cmp_recrf_rate: [0; 2],
            mv: [int_mv { as_int: 0 }; 7],
            ref_frame_index: [0; 2],
        };
        av1_set_mv_col_limits(
            mi_params,
            &raw mut (*x).mv_limits,
            mi_col,
            mi_width,
            (*tpl_data).border_in_pixels,
        );
        (*xd).mb_to_left_edge = -(mi_col
            * ((1 as core::ffi::c_int) << 2 as core::ffi::c_int)
            * 8 as core::ffi::c_int);
        (*xd).mb_to_right_edge = ((*mi_params).mi_cols - mi_width - mi_col)
            * 8 as core::ffi::c_int;
        mode_estimation(
            cpi,
            tpl_txfm_stats,
            tpl_tmp_buffers,
            x,
            mi_row,
            mi_col,
            bsize,
            tx_size,
            &raw mut tpl_stats,
        );
        tpl_model_store(
            (*tpl_frame).tpl_stats_ptr,
            mi_row,
            mi_col,
            (*tpl_frame).stride,
            &raw mut tpl_stats,
            block_mis_log2 as uint8_t,
        );
        if use_extrc != 0 {
            let block_index: core::ffi::c_int = av1_tpl_ptr_pos(
                mi_row,
                mi_col,
                cols,
                block_mis_log2 as uint8_t,
            ) as core::ffi::c_int;
            if cfg!(debug_assertions) as core::ffi::c_int != 0
                && !(block_index < (*tpl_frame_stats_before_propagation).num_blocks)
            {
                crate::platform::ferrisma_assert_fail(
                    b"block_index < tpl_frame_stats_before_propagation->num_blocks\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1605 as core::ffi::c_uint,
                    (::core::mem::transmute::<
                        [u8; 26],
                        [core::ffi::c_char; 26],
                    >(*b"av1_mc_flow_dispenser_row\0"))
                        .as_ptr(),
                );
            } else {};
            let mut block_stats: *mut AomTplBlockStats = &raw mut *((*tpl_frame_stats_before_propagation)
                .block_stats_list)
                .offset(block_index as isize) as *mut AomTplBlockStats;
            tpl_store_before_propagation(
                cpi,
                block_stats,
                &raw mut tpl_stats,
                mi_row,
                mi_col,
            );
        }
        (Some(((*tpl_row_mt).sync_write_ptr).expect("non-null function pointer")))
            .expect(
                "non-null function pointer",
            )(
            &raw mut (*tpl_data).tpl_mt_sync,
            tplb_row,
            tplb_col_in_tile,
            tplb_cols_in_tile,
        );
        mi_col += mi_width;
        tplb_col_in_tile += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn mc_flow_dispenser(mut cpi: *mut AV1_COMP) {
    let mut cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mi_params: *const CommonModeInfoParams = &raw mut (*cm).mi_params;
    let mut td: *mut ThreadData = &raw mut (*cpi).td;
    let mut x: *mut MACROBLOCK = &raw mut (*td).mb;
    let mut xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let bsize: BLOCK_SIZE = convert_length_to_bsize(
        (*(*cpi).ppi).tpl_data.tpl_bsize_1d as core::ffi::c_int,
    ) as BLOCK_SIZE;
    let tx_size: TX_SIZE = max_txsize_lookup[bsize as usize];
    let mi_height: core::ffi::c_int = mi_size_high[bsize as usize] as core::ffi::c_int;
    let mut mi_row: core::ffi::c_int = 0 as core::ffi::c_int;
    while mi_row < (*mi_params).mi_rows {
        av1_set_mv_row_limits(
            mi_params,
            &raw mut (*x).mv_limits,
            mi_row,
            mi_height,
            (*(*cpi).ppi).tpl_data.border_in_pixels,
        );
        (*xd).mb_to_top_edge = -(mi_row
            * ((1 as core::ffi::c_int) << 2 as core::ffi::c_int)
            * 8 as core::ffi::c_int);
        (*xd).mb_to_bottom_edge = ((*mi_params).mi_rows - mi_height - mi_row)
            * ((1 as core::ffi::c_int) << 2 as core::ffi::c_int) * 8 as core::ffi::c_int;
        av1_mc_flow_dispenser_row(
            cpi,
            &raw mut (*td).tpl_txfm_stats,
            &raw mut (*td).tpl_tmp_buffers,
            x,
            mi_row,
            bsize,
            tx_size,
        );
        mi_row += mi_height;
    }
}
unsafe extern "C-unwind" fn mc_flow_synthesizer(
    mut tpl_data: *mut TplParams,
    mut frame_idx: core::ffi::c_int,
    mut mi_rows: core::ffi::c_int,
    mut mi_cols: core::ffi::c_int,
) {
    if frame_idx == 0 {
        return;
    }
    let bsize: BLOCK_SIZE = convert_length_to_bsize(
        (*tpl_data).tpl_bsize_1d as core::ffi::c_int,
    ) as BLOCK_SIZE;
    let mi_height: core::ffi::c_int = mi_size_high[bsize as usize] as core::ffi::c_int;
    let mi_width: core::ffi::c_int = mi_size_wide[bsize as usize] as core::ffi::c_int;
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(mi_height
            == (1 as core::ffi::c_int)
                << (*tpl_data).tpl_stats_block_mis_log2 as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"mi_height == (1 << tpl_data->tpl_stats_block_mis_log2)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                as *const core::ffi::c_char,
            1647 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 20],
                [core::ffi::c_char; 20],
            >(*b"mc_flow_synthesizer\0"))
                .as_ptr(),
        );
    } else {};
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(mi_width
            == (1 as core::ffi::c_int)
                << (*tpl_data).tpl_stats_block_mis_log2 as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"mi_width == (1 << tpl_data->tpl_stats_block_mis_log2)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                as *const core::ffi::c_char,
            1648 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 20],
                [core::ffi::c_char; 20],
            >(*b"mc_flow_synthesizer\0"))
                .as_ptr(),
        );
    } else {};
    let mut mi_row: core::ffi::c_int = 0 as core::ffi::c_int;
    while mi_row < mi_rows {
        let mut mi_col: core::ffi::c_int = 0 as core::ffi::c_int;
        while mi_col < mi_cols {
            tpl_model_update(tpl_data, mi_row, mi_col, frame_idx);
            mi_col += mi_width;
        }
        mi_row += mi_height;
    }
}
#[inline]
unsafe extern "C-unwind" fn init_gop_frames_for_tpl(
    mut cpi: *mut AV1_COMP,
    init_frame_params: *const EncodeFrameParams,
    mut gf_group: *mut GF_GROUP,
    mut tpl_group_frames: *mut core::ffi::c_int,
    mut pframe_qindex: *mut core::ffi::c_int,
) -> core::ffi::c_int {
    let mut cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !((*cpi).gf_frame_index as core::ffi::c_int == 0 as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"cpi->gf_frame_index == 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                as *const core::ffi::c_char,
            1664 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 24],
                [core::ffi::c_char; 24],
            >(*b"init_gop_frames_for_tpl\0"))
                .as_ptr(),
        );
    } else {};
    *pframe_qindex = 0 as core::ffi::c_int;
    let mut leaf_frame_qindex: core::ffi::c_int = *pframe_qindex;
    let mut ref_frame_map_pairs: [RefFrameMapPair; 8] = [RefFrameMapPair {
        pyr_level: 0,
        disp_order: 0,
    }; 8];
    init_ref_map_pair(cpi, ref_frame_map_pairs.as_mut_ptr());
    let mut remapped_ref_idx: [core::ffi::c_int; 8] = [0; 8];
    let mut frame_params: EncodeFrameParams = *init_frame_params;
    let tpl_data: *mut TplParams = &raw mut (*(*cpi).ppi).tpl_data;
    let mut ref_picture_map: [core::ffi::c_int; 8] = [0; 8];
    let mut has_prev_arf: core::ffi::c_int = 0 as core::ffi::c_int;
    let mut i: core::ffi::c_int = 0 as core::ffi::c_int;
    while i < REF_FRAMES as core::ffi::c_int {
        if frame_params.frame_type as core::ffi::c_int == KEY_FRAME as core::ffi::c_int {
            let fresh1 = &raw mut (*((*tpl_data).tpl_frame)
                .offset((-i - 1 as core::ffi::c_int) as isize))
                .gf_picture;
            *fresh1 = 0 as *const YV12_BUFFER_CONFIG;
            let fresh2 = &raw mut (*((*tpl_data).tpl_frame)
                .offset((-i - 1 as core::ffi::c_int) as isize))
                .rec_picture;
            *fresh2 = 0 as *mut YV12_BUFFER_CONFIG;
            (*((*tpl_data).tpl_frame).offset((-i - 1 as core::ffi::c_int) as isize))
                .frame_display_index = 0 as uint32_t;
        } else {
            if (*(*cm).ref_frame_map[i as usize]).display_order_hint as int64_t
                == (*tpl_data).prev_gop_arf_disp_order
            {
                let fresh3 = &raw mut (*((*tpl_data).tpl_frame)
                    .offset((-i - 1 as core::ffi::c_int) as isize))
                    .gf_picture;
                *fresh3 = &raw mut (*tpl_data).prev_gop_arf_src;
                let fresh4 = &raw mut (*((*tpl_data).tpl_frame)
                    .offset((-i - 1 as core::ffi::c_int) as isize))
                    .rec_picture;
                *fresh4 = &raw mut (*tpl_data).prev_gop_arf_tpl_recon;
                has_prev_arf = 1 as core::ffi::c_int;
            } else {
                let fresh5 = &raw mut (*((*tpl_data).tpl_frame)
                    .offset((-i - 1 as core::ffi::c_int) as isize))
                    .gf_picture;
                *fresh5 = &raw mut (**((*cm).ref_frame_map).as_mut_ptr().offset(i as isize))
                    .buf;
                let fresh6 = &raw mut (*((*tpl_data).tpl_frame)
                    .offset((-i - 1 as core::ffi::c_int) as isize))
                    .rec_picture;
                *fresh6 = &raw mut (**((*cm).ref_frame_map).as_mut_ptr().offset(i as isize))
                    .buf;
            }
            (*((*tpl_data).tpl_frame).offset((-i - 1 as core::ffi::c_int) as isize))
                .frame_display_index = (*(*cm).ref_frame_map[i as usize])
                .display_order_hint as uint32_t;
        }
        ref_picture_map[i as usize] = -i - 1 as core::ffi::c_int;
        i += 1;
    }
    if frame_params.frame_type as core::ffi::c_int != KEY_FRAME as core::ffi::c_int
        && has_prev_arf == 0
    {
        (*tpl_data).prev_gop_arf_disp_order = -(1 as core::ffi::c_int) as int64_t;
    }
    *tpl_group_frames = 0 as core::ffi::c_int;
    let mut gf_index: core::ffi::c_int = 0;
    let mut process_frame_count: core::ffi::c_int = 0 as core::ffi::c_int;
    let gop_length: core::ffi::c_int = get_gop_length(gf_group) as core::ffi::c_int;
    gf_index = 0 as core::ffi::c_int;
    while gf_index < gop_length {
        let mut tpl_frame: *mut TplDepFrame = &raw mut *((*tpl_data).tpl_frame)
            .offset(gf_index as isize) as *mut TplDepFrame;
        let mut frame_update_type: FRAME_UPDATE_TYPE = (*gf_group)
            .update_type[gf_index as usize];
        let mut lookahead_index: core::ffi::c_int = (*gf_group)
            .cur_frame_idx[gf_index as usize] as core::ffi::c_int
            + (*gf_group).arf_src_offset[gf_index as usize] as core::ffi::c_int;
        frame_params.show_frame = (frame_update_type as core::ffi::c_int
            != ARF_UPDATE as core::ffi::c_int
            && frame_update_type as core::ffi::c_int
                != INTNL_ARF_UPDATE as core::ffi::c_int) as core::ffi::c_int;
        frame_params.show_existing_frame = (frame_update_type as core::ffi::c_int
            == INTNL_OVERLAY_UPDATE as core::ffi::c_int
            || frame_update_type as core::ffi::c_int
                == OVERLAY_UPDATE as core::ffi::c_int) as core::ffi::c_int;
        frame_params.frame_type = (*gf_group).frame_type[gf_index as usize];
        if frame_update_type as core::ffi::c_int == LF_UPDATE as core::ffi::c_int {
            *pframe_qindex = (*gf_group).q_val[gf_index as usize];
            leaf_frame_qindex = *pframe_qindex;
            if (*cpi).oxcf.rc_cfg.mode as core::ffi::c_uint
                == AOM_VBR as core::ffi::c_int as core::ffi::c_uint
            {
                let bit_depth: core::ffi::c_int = (*(*cm).seq_params).bit_depth
                    as core::ffi::c_int;
                let q_val: core::ffi::c_double = av1_convert_qindex_to_q(
                    *pframe_qindex,
                    bit_depth as aom_bit_depth_t,
                ) as core::ffi::c_double;
                let qindex_ratio: core::ffi::c_double = *pframe_qindex
                    as core::ffi::c_double / MAXQ as core::ffi::c_double;
                let qstep_ratio: core::ffi::c_double = 1.0f64
                    - qindex_ratio * qindex_ratio * 0.5f64;
                let delta_qindex: core::ffi::c_int = av1_compute_qdelta(
                    &raw mut (*cpi).rc,
                    q_val,
                    q_val * qstep_ratio,
                    bit_depth as aom_bit_depth_t,
                ) as core::ffi::c_int;
                *pframe_qindex = if *pframe_qindex + delta_qindex
                    < 120 as core::ffi::c_int
                {
                    120 as core::ffi::c_int
                } else if *pframe_qindex + delta_qindex > 220 as core::ffi::c_int {
                    220 as core::ffi::c_int
                } else {
                    *pframe_qindex + delta_qindex
                };
            }
        }
        let mut buf: *const lookahead_entry = av1_lookahead_peek(
            (*(*cpi).ppi).lookahead,
            lookahead_index,
            (*cpi).compressor_stage,
        );
        if buf.is_null() {
            break;
        }
        (*tpl_frame).gf_picture = &(*buf).img;
        let mut frame_diff: FRAME_DIFF = FRAME_DIFF { sum: 0, sse: 0 };
        let mut tf_buf: *const YV12_BUFFER_CONFIG = av1_tf_info_get_filtered_buf(
            &raw mut (*(*cpi).ppi).tf_info,
            gf_index,
            &raw mut frame_diff,
        );
        if !tf_buf.is_null() {
            (*tpl_frame).gf_picture = tf_buf;
        }
        (*tpl_frame).frame_display_index = (lookahead_index as core::ffi::c_uint)
            .wrapping_add((*cm).current_frame.frame_number) as uint32_t;
        if cfg!(debug_assertions) as core::ffi::c_int != 0
            && !((*buf).display_idx
                == (*cpi).frame_index_set.show_frame_count + lookahead_index)
        {
            crate::platform::ferrisma_assert_fail(
                b"buf->display_idx == cpi->frame_index_set.show_frame_count + lookahead_index\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                    as *const core::ffi::c_char,
                1761 as core::ffi::c_uint,
                (::core::mem::transmute::<
                    [u8; 24],
                    [core::ffi::c_char; 24],
                >(*b"init_gop_frames_for_tpl\0"))
                    .as_ptr(),
            );
        } else {};
        if frame_update_type as core::ffi::c_int != OVERLAY_UPDATE as core::ffi::c_int
            && frame_update_type as core::ffi::c_int
                != INTNL_OVERLAY_UPDATE as core::ffi::c_int
        {
            (*tpl_frame).rec_picture = &raw mut *((*tpl_data).tpl_rec_pool)
                .as_mut_ptr()
                .offset(process_frame_count as isize) as *mut YV12_BUFFER_CONFIG;
            (*tpl_frame).tpl_stats_ptr = (*tpl_data)
                .tpl_stats_pool[process_frame_count as usize];
            process_frame_count += 1;
        }
        let true_disp: core::ffi::c_int = (*tpl_frame).frame_display_index
            as core::ffi::c_int;
        av1_get_ref_frames(
            ref_frame_map_pairs.as_mut_ptr(),
            true_disp,
            cpi,
            gf_index,
            0 as core::ffi::c_int,
            remapped_ref_idx.as_mut_ptr(),
        );
        let mut refresh_mask: core::ffi::c_int = av1_get_refresh_frame_flags(
            cpi,
            &raw mut frame_params,
            frame_update_type,
            gf_index,
            true_disp,
            ref_frame_map_pairs.as_mut_ptr(),
        );
        if (*(*cpi).ppi).gf_group.is_frame_non_ref[gf_index as usize] {
            refresh_mask = 0 as core::ffi::c_int;
        }
        let mut refresh_frame_map_index: core::ffi::c_int = av1_get_refresh_ref_frame_map(
            refresh_mask,
        );
        if refresh_frame_map_index < REF_FRAMES as core::ffi::c_int
            && refresh_frame_map_index != INVALID_IDX
        {
            ref_frame_map_pairs[refresh_frame_map_index as usize].disp_order = if 0
                as core::ffi::c_int > true_disp
            {
                0 as core::ffi::c_int
            } else {
                true_disp
            };
            ref_frame_map_pairs[refresh_frame_map_index as usize].pyr_level = get_true_pyr_level(
                (*gf_group).layer_depth[gf_index as usize],
                true_disp,
                (*(*cpi).ppi).gf_group.max_layer_depth,
            );
        }
        let mut i_0: core::ffi::c_int = LAST_FRAME as core::ffi::c_int;
        while i_0 <= ALTREF_FRAME as core::ffi::c_int {
            (*tpl_frame)
                .ref_map_index[(i_0 - LAST_FRAME as core::ffi::c_int) as usize] = ref_picture_map[remapped_ref_idx[(i_0
                - LAST_FRAME as core::ffi::c_int) as usize] as usize];
            i_0 += 1;
        }
        if refresh_mask != 0 {
            ref_picture_map[refresh_frame_map_index as usize] = gf_index;
        }
        *tpl_group_frames += 1;
        gf_index += 1;
    }
    let tpl_extend: core::ffi::c_int = (*cpi).oxcf.gf_cfg.lag_in_frames
        - MAX_GF_INTERVAL;
    let mut extend_frame_count: core::ffi::c_int = 0 as core::ffi::c_int;
    let mut extend_frame_length: core::ffi::c_int = if tpl_extend
        < (*cpi).rc.frames_to_key - (*(*cpi).ppi).p_rc.baseline_gf_interval
    {
        tpl_extend
    } else {
        (*cpi).rc.frames_to_key - (*(*cpi).ppi).p_rc.baseline_gf_interval
    };
    let mut frame_display_index: core::ffi::c_int = (*gf_group)
        .cur_frame_idx[(gop_length - 1 as core::ffi::c_int) as usize] as core::ffi::c_int
        + (*gf_group).arf_src_offset[(gop_length - 1 as core::ffi::c_int) as usize]
            as core::ffi::c_int + 1 as core::ffi::c_int;
    while gf_index < MAX_TPL_FRAME_IDX && extend_frame_count < extend_frame_length {
        let mut tpl_frame_0: *mut TplDepFrame = &raw mut *((*tpl_data).tpl_frame)
            .offset(gf_index as isize) as *mut TplDepFrame;
        let mut frame_update_type_0: FRAME_UPDATE_TYPE = LF_UPDATE as core::ffi::c_int
            as FRAME_UPDATE_TYPE;
        frame_params.show_frame = (frame_update_type_0 as core::ffi::c_int
            != ARF_UPDATE as core::ffi::c_int
            && frame_update_type_0 as core::ffi::c_int
                != INTNL_ARF_UPDATE as core::ffi::c_int) as core::ffi::c_int;
        frame_params.show_existing_frame = (frame_update_type_0 as core::ffi::c_int
            == INTNL_OVERLAY_UPDATE as core::ffi::c_int) as core::ffi::c_int;
        frame_params.frame_type = INTER_FRAME as core::ffi::c_int as FRAME_TYPE;
        let mut lookahead_index_0: core::ffi::c_int = frame_display_index;
        let mut buf_0: *mut lookahead_entry = av1_lookahead_peek(
            (*(*cpi).ppi).lookahead,
            lookahead_index_0,
            (*cpi).compressor_stage,
        );
        if buf_0.is_null() {
            break;
        }
        (*tpl_frame_0).gf_picture = &raw mut (*buf_0).img;
        (*tpl_frame_0).rec_picture = &raw mut *((*tpl_data).tpl_rec_pool)
            .as_mut_ptr()
            .offset(process_frame_count as isize) as *mut YV12_BUFFER_CONFIG;
        (*tpl_frame_0).tpl_stats_ptr = (*tpl_data)
            .tpl_stats_pool[process_frame_count as usize];
        (*tpl_frame_0).frame_display_index = (frame_display_index as core::ffi::c_uint)
            .wrapping_add((*cm).current_frame.frame_number) as uint32_t;
        process_frame_count += 1;
        (*gf_group).update_type[gf_index as usize] = LF_UPDATE as core::ffi::c_int
            as FRAME_UPDATE_TYPE;
        (*gf_group).q_val[gf_index as usize] = leaf_frame_qindex;
        let true_disp_0: core::ffi::c_int = (*tpl_frame_0).frame_display_index
            as core::ffi::c_int;
        av1_get_ref_frames(
            ref_frame_map_pairs.as_mut_ptr(),
            true_disp_0,
            cpi,
            gf_index,
            0 as core::ffi::c_int,
            remapped_ref_idx.as_mut_ptr(),
        );
        let mut refresh_mask_0: core::ffi::c_int = av1_get_refresh_frame_flags(
            cpi,
            &raw mut frame_params,
            frame_update_type_0,
            gf_index,
            true_disp_0,
            ref_frame_map_pairs.as_mut_ptr(),
        );
        let mut refresh_frame_map_index_0: core::ffi::c_int = av1_get_refresh_ref_frame_map(
            refresh_mask_0,
        );
        if refresh_frame_map_index_0 < REF_FRAMES as core::ffi::c_int
            && refresh_frame_map_index_0 != INVALID_IDX
        {
            ref_frame_map_pairs[refresh_frame_map_index_0 as usize].disp_order = if 0
                as core::ffi::c_int > true_disp_0
            {
                0 as core::ffi::c_int
            } else {
                true_disp_0
            };
            ref_frame_map_pairs[refresh_frame_map_index_0 as usize].pyr_level = get_true_pyr_level(
                (*gf_group).layer_depth[gf_index as usize],
                true_disp_0,
                (*(*cpi).ppi).gf_group.max_layer_depth,
            );
        }
        let mut i_1: core::ffi::c_int = LAST_FRAME as core::ffi::c_int;
        while i_1 <= ALTREF_FRAME as core::ffi::c_int {
            (*tpl_frame_0)
                .ref_map_index[(i_1 - LAST_FRAME as core::ffi::c_int) as usize] = ref_picture_map[remapped_ref_idx[(i_1
                - LAST_FRAME as core::ffi::c_int) as usize] as usize];
            i_1 += 1;
        }
        (*tpl_frame_0)
            .ref_map_index[(ALTREF_FRAME as core::ffi::c_int
            - LAST_FRAME as core::ffi::c_int) as usize] = -(1 as core::ffi::c_int);
        (*tpl_frame_0)
            .ref_map_index[(LAST3_FRAME as core::ffi::c_int
            - LAST_FRAME as core::ffi::c_int) as usize] = -(1 as core::ffi::c_int);
        (*tpl_frame_0)
            .ref_map_index[(BWDREF_FRAME as core::ffi::c_int
            - LAST_FRAME as core::ffi::c_int) as usize] = -(1 as core::ffi::c_int);
        (*tpl_frame_0)
            .ref_map_index[(ALTREF2_FRAME as core::ffi::c_int
            - LAST_FRAME as core::ffi::c_int) as usize] = -(1 as core::ffi::c_int);
        if refresh_mask_0 != 0 {
            ref_picture_map[refresh_frame_map_index_0 as usize] = gf_index;
        }
        *tpl_group_frames += 1;
        extend_frame_count += 1;
        frame_display_index += 1;
        gf_index += 1;
    }
    return extend_frame_count;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_init_tpl_stats")]
pub unsafe extern "C-unwind" fn av1_init_tpl_stats(tpl_data: *mut TplParams) {
    (*tpl_data).ready = 0 as core::ffi::c_int;
    set_tpl_stats_block_size(
        &raw mut (*tpl_data).tpl_stats_block_mis_log2,
        &raw mut (*tpl_data).tpl_bsize_1d,
    );
    let mut frame_idx: core::ffi::c_int = 0 as core::ffi::c_int;
    while frame_idx
        < MAX_TPL_FRAME_IDX + REF_FRAMES as core::ffi::c_int + 1 as core::ffi::c_int
    {
        let mut tpl_frame: *mut TplDepFrame = &raw mut *((*tpl_data).tpl_stats_buffer)
            .as_mut_ptr()
            .offset(frame_idx as isize) as *mut TplDepFrame;
        (*tpl_frame).is_valid = 0 as uint8_t;
        frame_idx += 1;
    }
    let mut frame_idx_0: core::ffi::c_int = 0 as core::ffi::c_int;
    while frame_idx_0 < MAX_LAG_BUFFERS {
        let mut tpl_frame_0: *mut TplDepFrame = &raw mut *((*tpl_data).tpl_stats_buffer)
            .as_mut_ptr()
            .offset(frame_idx_0 as isize) as *mut TplDepFrame;
        if !((*tpl_data).tpl_stats_pool[frame_idx_0 as usize]).is_null() {
            memset(
                (*tpl_data).tpl_stats_pool[frame_idx_0 as usize]
                    as *mut core::ffi::c_void,
                0 as core::ffi::c_int,
                (((*tpl_frame_0).height * (*tpl_frame_0).width) as size_t)
                    .wrapping_mul(::core::mem::size_of::<TplDepStats>() as size_t),
            );
        }
        frame_idx_0 += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_tpl_stats_ready")]
pub unsafe extern "C-unwind" fn av1_tpl_stats_ready(
    mut tpl_data: *const TplParams,
    mut gf_frame_index: core::ffi::c_int,
) -> core::ffi::c_int {
    if (*tpl_data).ready == 0 as core::ffi::c_int {
        return 0 as core::ffi::c_int;
    }
    if gf_frame_index >= MAX_TPL_FRAME_IDX {
        return 0 as core::ffi::c_int;
    }
    return (*((*tpl_data).tpl_frame).offset(gf_frame_index as isize)).is_valid
        as core::ffi::c_int;
}
#[inline]
unsafe extern "C-unwind" fn eval_gop_length(
    mut beta: *mut core::ffi::c_double,
    mut gop_eval: core::ffi::c_int,
) -> core::ffi::c_int {
    match gop_eval {
        1 => {
            return (*beta.offset(0 as core::ffi::c_int as isize)
                >= *beta.offset(1 as core::ffi::c_int as isize) + 0.7f64
                && *beta.offset(0 as core::ffi::c_int as isize) > 3.0f64)
                as core::ffi::c_int;
        }
        2 => {
            if *beta.offset(0 as core::ffi::c_int as isize)
                >= *beta.offset(1 as core::ffi::c_int as isize) + 0.4f64
                && *beta.offset(0 as core::ffi::c_int as isize) > 1.6f64
            {
                return 1 as core::ffi::c_int
            } else if *beta.offset(0 as core::ffi::c_int as isize)
                < *beta.offset(1 as core::ffi::c_int as isize) + 0.1f64
                || *beta.offset(0 as core::ffi::c_int as isize) <= 1.4f64
            {
                return 0 as core::ffi::c_int
            } else {
                return 2 as core::ffi::c_int
            }
        }
        3 => {
            return (*beta.offset(0 as core::ffi::c_int as isize) > 1.1f64)
                as core::ffi::c_int;
        }
        _ => return 2 as core::ffi::c_int,
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_tpl_preload_rc_estimate")]
pub unsafe extern "C-unwind" fn av1_tpl_preload_rc_estimate(
    mut cpi: *mut AV1_COMP,
    frame_params: *const EncodeFrameParams,
) {
    let mut cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mut gf_group: *mut GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let mut bottom_index: core::ffi::c_int = 0;
    let mut top_index: core::ffi::c_int = 0;
    if (*cpi).use_ducky_encode != 0 {
        return;
    }
    (*cm).current_frame.frame_type = (*frame_params).frame_type;
    let mut gf_index: core::ffi::c_int = (*cpi).gf_frame_index as core::ffi::c_int;
    while gf_index < (*gf_group).size {
        (*cm).current_frame.frame_type = (*gf_group).frame_type[gf_index as usize];
        (*cm).show_frame = ((*gf_group).update_type[gf_index as usize]
            as core::ffi::c_int != ARF_UPDATE as core::ffi::c_int
            && (*gf_group).update_type[gf_index as usize] as core::ffi::c_int
                != INTNL_ARF_UPDATE as core::ffi::c_int) as core::ffi::c_int;
        (*gf_group).q_val[gf_index as usize] = av1_rc_pick_q_and_bounds(
            cpi as *mut AV1_COMP,
            (*cm).width,
            (*cm).height,
            gf_index,
            &raw mut bottom_index,
            &raw mut top_index,
        );
        gf_index += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn skip_tpl_for_frame(
    mut gf_group: *const GF_GROUP,
    mut frame_idx: core::ffi::c_int,
    mut gop_eval: core::ffi::c_int,
    mut approx_gop_eval: core::ffi::c_int,
    mut reduce_num_frames: core::ffi::c_int,
) -> core::ffi::c_int {
    let num_arf_layers: core::ffi::c_int = if gop_eval == 2 as core::ffi::c_int {
        3 as core::ffi::c_int
    } else {
        2 as core::ffi::c_int
    };
    let gop_length: core::ffi::c_int = get_gop_length(gf_group) as core::ffi::c_int;
    if (*gf_group).update_type[frame_idx as usize] as core::ffi::c_int
        == INTNL_OVERLAY_UPDATE as core::ffi::c_int
        || (*gf_group).update_type[frame_idx as usize] as core::ffi::c_int
            == OVERLAY_UPDATE as core::ffi::c_int
    {
        return 1 as core::ffi::c_int;
    }
    if approx_gop_eval != 0
        && ((*gf_group).layer_depth[frame_idx as usize] > num_arf_layers
            || frame_idx >= gop_length)
    {
        return 1 as core::ffi::c_int;
    }
    if reduce_num_frames != 0
        && (*gf_group).update_type[frame_idx as usize] as core::ffi::c_int
            == LF_UPDATE as core::ffi::c_int && frame_idx < gop_length
    {
        return 1 as core::ffi::c_int;
    }
    return 0 as core::ffi::c_int;
}
unsafe extern "C-unwind" fn get_frame_importance(
    mut tpl_data: *const TplParams,
    mut gf_frame_index: core::ffi::c_int,
) -> core::ffi::c_double {
    let mut tpl_frame: *const TplDepFrame = &raw mut *((*tpl_data).tpl_frame)
        .offset(gf_frame_index as isize) as *mut TplDepFrame;
    let mut tpl_stats: *const TplDepStats = (*tpl_frame).tpl_stats_ptr;
    let tpl_stride: core::ffi::c_int = (*tpl_frame).stride;
    let mut intra_cost_base: core::ffi::c_double = 0 as core::ffi::c_int
        as core::ffi::c_double;
    let mut mc_dep_cost_base: core::ffi::c_double = 0 as core::ffi::c_int
        as core::ffi::c_double;
    let mut cbcmp_base: core::ffi::c_double = 1 as core::ffi::c_int
        as core::ffi::c_double;
    let step: core::ffi::c_int = (1 as core::ffi::c_int)
        << (*tpl_data).tpl_stats_block_mis_log2 as core::ffi::c_int;
    let mut row: core::ffi::c_int = 0 as core::ffi::c_int;
    while row < (*tpl_frame).mi_rows {
        let mut col: core::ffi::c_int = 0 as core::ffi::c_int;
        while col < (*tpl_frame).mi_cols {
            let mut this_stats: *const TplDepStats = &*tpl_stats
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
                ) as *const TplDepStats;
            let mut cbcmp: core::ffi::c_double = (*this_stats).srcrf_dist
                as core::ffi::c_double;
            let mc_dep_delta: int64_t = ((*this_stats).mc_dep_rate
                * (*tpl_frame).base_rdmult as int64_t
                + ((1 as core::ffi::c_int) << 9 as core::ffi::c_int
                    >> 1 as core::ffi::c_int) as int64_t >> 9 as core::ffi::c_int)
                + (*this_stats).mc_dep_dist
                    * ((1 as core::ffi::c_int) << RDDIV_BITS) as int64_t;
            let mut dist_scaled: core::ffi::c_double = ((*this_stats).recrf_dist
                << RDDIV_BITS) as core::ffi::c_double;
            dist_scaled = if dist_scaled > 1 as core::ffi::c_int as core::ffi::c_double {
                dist_scaled
            } else {
                1 as core::ffi::c_int as core::ffi::c_double
            };
            intra_cost_base += log(dist_scaled) * cbcmp;
            mc_dep_cost_base
                += log(dist_scaled + mc_dep_delta as core::ffi::c_double) * cbcmp;
            cbcmp_base += cbcmp;
            col += step;
        }
        row += step;
    }
    return exp((mc_dep_cost_base - intra_cost_base) / cbcmp_base);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_free_tpl_gop_stats")]
pub unsafe extern "C-unwind" fn av1_free_tpl_gop_stats(
    mut extrc_tpl_gop_stats: *mut AomTplGopStats,
) {
    if extrc_tpl_gop_stats.is_null()
        || ((*extrc_tpl_gop_stats).frame_stats_list).is_null()
    {
        return;
    }
    let mut frame_index: core::ffi::c_int = 0 as core::ffi::c_int;
    while frame_index < (*extrc_tpl_gop_stats).size {
        let mut this_frame_stats: *mut AomTplFrameStats = &raw mut *((*extrc_tpl_gop_stats)
            .frame_stats_list)
            .offset(frame_index as isize) as *mut AomTplFrameStats;
        aom_free((*this_frame_stats).block_stats_list as *mut core::ffi::c_void);
        (*this_frame_stats).block_stats_list = 0 as *mut AomTplBlockStats;
        frame_index += 1;
    }
    aom_free((*extrc_tpl_gop_stats).frame_stats_list as *mut core::ffi::c_void);
    (*extrc_tpl_gop_stats).frame_stats_list = 0 as *mut AomTplFrameStats;
    (*extrc_tpl_gop_stats).size = 0 as core::ffi::c_int;
}
unsafe extern "C-unwind" fn init_tpl_stats_before_propagation(
    mi_params: *mut CommonModeInfoParams,
    mut error_info: *mut aom_internal_error_info,
    mut extrc_tpl_gop_stats: *mut AomTplGopStats,
    mut tpl_stats: *mut TplParams,
    mut tpl_gop_frames: core::ffi::c_int,
    mut frame_width: core::ffi::c_int,
    mut frame_height: core::ffi::c_int,
) {
    av1_free_tpl_gop_stats(extrc_tpl_gop_stats);
    if cfg!(debug_assertions) as core::ffi::c_int != 0 && (*error_info).setjmp == 0
    {
        crate::platform::ferrisma_assert_fail(
            b"(error_info)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                as *const core::ffi::c_char,
            2051 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 34],
                [core::ffi::c_char; 34],
            >(*b"init_tpl_stats_before_propagation\0"))
                .as_ptr(),
        );
    } else {};
    (*extrc_tpl_gop_stats).frame_stats_list = aom_calloc(
        tpl_gop_frames as size_t,
        ::core::mem::size_of::<AomTplFrameStats>() as size_t,
    ) as *mut AomTplFrameStats;
    if ((*extrc_tpl_gop_stats).frame_stats_list).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                error_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate extrc_tpl_gop_stats->frame_stats_list at %s:%d\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                    as *const core::ffi::c_char,
                2051 as core::ffi::c_int,
            );
        } else {
            aom_internal_error(
                error_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate extrc_tpl_gop_stats->frame_stats_list\0"
                    as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    (*extrc_tpl_gop_stats).size = tpl_gop_frames;
    let mut frame_index: core::ffi::c_int = 0 as core::ffi::c_int;
    while frame_index < tpl_gop_frames {
        let block_mis_log2: core::ffi::c_int = (*tpl_stats).tpl_stats_block_mis_log2
            as core::ffi::c_int;
        let mi_to_blocks: core::ffi::c_int = (1 as core::ffi::c_int) << block_mis_log2;
        let block_rows: core::ffi::c_int = ((*mi_params).mi_rows + mi_to_blocks
            - 1 as core::ffi::c_int) / mi_to_blocks;
        let block_cols: core::ffi::c_int = ((*mi_params).mi_cols + mi_to_blocks
            - 1 as core::ffi::c_int) / mi_to_blocks;
        let mut this_frame_stats: *mut AomTplFrameStats = &raw mut *((*extrc_tpl_gop_stats)
            .frame_stats_list)
            .offset(frame_index as isize) as *mut AomTplFrameStats;
        if cfg!(debug_assertions) as core::ffi::c_int != 0
            && (*error_info).setjmp == 0
        {
            crate::platform::ferrisma_assert_fail(
                b"(error_info)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                    as *const core::ffi::c_char,
                2065 as core::ffi::c_uint,
                (::core::mem::transmute::<
                    [u8; 34],
                    [core::ffi::c_char; 34],
                >(*b"init_tpl_stats_before_propagation\0"))
                    .as_ptr(),
            );
        } else {};
        (*this_frame_stats).block_stats_list = aom_calloc(
            (block_rows * block_cols) as size_t,
            ::core::mem::size_of::<AomTplBlockStats>() as size_t,
        ) as *mut AomTplBlockStats;
        if ((*this_frame_stats).block_stats_list).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    error_info,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate this_frame_stats->block_stats_list at %s:%d\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                        as *const core::ffi::c_char,
                    2065 as core::ffi::c_int,
                );
            } else {
                aom_internal_error(
                    error_info,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate this_frame_stats->block_stats_list\0"
                        as *const u8 as *const core::ffi::c_char,
                );
            }
        }
        (*this_frame_stats).num_blocks = block_rows * block_cols;
        (*this_frame_stats).frame_width = frame_width;
        (*this_frame_stats).frame_height = frame_height;
        frame_index += 1;
    }
}
unsafe extern "C-unwind" fn trim_tpl_stats(
    mut error_info: *mut aom_internal_error_info,
    mut extrc_tpl_gop_stats: *mut AomTplGopStats,
    mut extra_frames: core::ffi::c_int,
) {
    let mut i: core::ffi::c_int = 0;
    let mut new_frame_stats: *mut AomTplFrameStats = 0 as *mut AomTplFrameStats;
    let new_size: core::ffi::c_int = (*extrc_tpl_gop_stats).size - extra_frames;
    if (*extrc_tpl_gop_stats).size <= extra_frames {
        aom_internal_error(
            error_info,
            AOM_CODEC_ERROR,
            b"The number of frames in AomTplGopStats is fewer than expected.\0"
                as *const u8 as *const core::ffi::c_char,
        );
    }
    if cfg!(debug_assertions) as core::ffi::c_int != 0 && (*error_info).setjmp == 0
    {
        crate::platform::ferrisma_assert_fail(
            b"(error_info)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                as *const core::ffi::c_char,
            2083 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 15],
                [core::ffi::c_char; 15],
            >(*b"trim_tpl_stats\0"))
                .as_ptr(),
        );
    } else {};
    new_frame_stats = aom_calloc(
        new_size as size_t,
        ::core::mem::size_of::<AomTplFrameStats>() as size_t,
    ) as *mut AomTplFrameStats;
    if new_frame_stats.is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                error_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate new_frame_stats at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                    as *const core::ffi::c_char,
                2083 as core::ffi::c_int,
            );
        } else {
            aom_internal_error(
                error_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate new_frame_stats\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    i = 0 as core::ffi::c_int;
    while i < new_size {
        let mut frame_stats: *mut AomTplFrameStats = &raw mut *((*extrc_tpl_gop_stats)
            .frame_stats_list)
            .offset(i as isize) as *mut AomTplFrameStats;
        let num_blocks: core::ffi::c_int = (*frame_stats).num_blocks;
        (*new_frame_stats.offset(i as isize)).num_blocks = (*frame_stats).num_blocks;
        (*new_frame_stats.offset(i as isize)).frame_width = (*frame_stats).frame_width;
        (*new_frame_stats.offset(i as isize)).frame_height = (*frame_stats).frame_height;
        (*new_frame_stats.offset(i as isize)).num_blocks = num_blocks;
        if cfg!(debug_assertions) as core::ffi::c_int != 0
            && (*error_info).setjmp == 0
        {
            crate::platform::ferrisma_assert_fail(
                b"(error_info)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                    as *const core::ffi::c_char,
                2093 as core::ffi::c_uint,
                (::core::mem::transmute::<
                    [u8; 15],
                    [core::ffi::c_char; 15],
                >(*b"trim_tpl_stats\0"))
                    .as_ptr(),
            );
        } else {};
        let fresh7 = &raw mut (*new_frame_stats.offset(i as isize)).block_stats_list;
        *fresh7 = aom_calloc(
            num_blocks as size_t,
            ::core::mem::size_of::<AomTplBlockStats>() as size_t,
        ) as *mut AomTplBlockStats;
        if ((*new_frame_stats.offset(i as isize)).block_stats_list).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    error_info,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate new_frame_stats[i].block_stats_list at %s:%d\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                        as *const core::ffi::c_char,
                    2093 as core::ffi::c_int,
                );
            } else {
                aom_internal_error(
                    error_info,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate new_frame_stats[i].block_stats_list\0"
                        as *const u8 as *const core::ffi::c_char,
                );
            }
        }
        memcpy(
            (*new_frame_stats.offset(i as isize)).block_stats_list
                as *mut core::ffi::c_void,
            (*frame_stats).block_stats_list as *const core::ffi::c_void,
            (num_blocks as size_t)
                .wrapping_mul(::core::mem::size_of::<AomTplBlockStats>() as size_t),
        );
        i += 1;
    }
    av1_free_tpl_gop_stats(extrc_tpl_gop_stats);
    (*extrc_tpl_gop_stats).size = new_size;
    (*extrc_tpl_gop_stats).frame_stats_list = new_frame_stats;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_tpl_setup_stats")]
pub unsafe extern "C-unwind" fn av1_tpl_setup_stats(
    mut cpi: *mut AV1_COMP,
    mut gop_eval: core::ffi::c_int,
    frame_params: *const EncodeFrameParams,
) -> core::ffi::c_int {
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !((*cpi).gf_frame_index as core::ffi::c_int == 0 as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"cpi->gf_frame_index == 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                as *const core::ffi::c_char,
            2107 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 20],
                [core::ffi::c_char; 20],
            >(*b"av1_tpl_setup_stats\0"))
                .as_ptr(),
        );
    } else {};
    let mut cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
    let tpl_row_mt: *mut AV1TplRowMultiThreadInfo = &raw mut (*mt_info).tpl_row_mt;
    let mut gf_group: *mut GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let mut this_frame_params: EncodeFrameParams = *frame_params;
    let tpl_data: *mut TplParams = &raw mut (*(*cpi).ppi).tpl_data;
    let mut approx_gop_eval: core::ffi::c_int = (gop_eval > 1 as core::ffi::c_int)
        as core::ffi::c_int;
    if (*cpi).superres_mode as core::ffi::c_uint
        != AOM_SUPERRES_NONE as core::ffi::c_int as core::ffi::c_uint
    {
        if cfg!(debug_assertions) as core::ffi::c_int != 0
            && !((*cpi).superres_mode as core::ffi::c_uint
                != AOM_SUPERRES_AUTO as core::ffi::c_int as core::ffi::c_uint)
        {
            crate::platform::ferrisma_assert_fail(
                b"cpi->superres_mode != AOM_SUPERRES_AUTO\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                    as *const core::ffi::c_char,
                2117 as core::ffi::c_uint,
                (::core::mem::transmute::<
                    [u8; 20],
                    [core::ffi::c_char; 20],
                >(*b"av1_tpl_setup_stats\0"))
                    .as_ptr(),
            );
        } else {};
        av1_init_tpl_stats(tpl_data);
        return 0 as core::ffi::c_int;
    }
    (*cm).current_frame.frame_type = (*frame_params).frame_type;
    let mut gf_index: core::ffi::c_int = (*cpi).gf_frame_index as core::ffi::c_int;
    while gf_index < (*gf_group).size {
        (*cm).current_frame.frame_type = (*gf_group).frame_type[gf_index as usize];
        av1_configure_buffer_updates(
            cpi,
            &raw mut this_frame_params.refresh_frame,
            (*gf_group).update_type[gf_index as usize],
            (*gf_group).refbuf_state[gf_index as usize],
            0 as core::ffi::c_int,
        );
        memcpy(
            &raw mut (*cpi).refresh_frame as *mut RefreshFrameInfo as *mut core::ffi::c_void,
            &raw mut this_frame_params.refresh_frame as *mut RefreshFrameInfo
                as *const core::ffi::c_void,
            ::core::mem::size_of::<RefreshFrameInfo>() as size_t,
        );
        gf_index += 1;
    }
    let mut pframe_qindex: core::ffi::c_int = 0;
    let mut tpl_gf_group_frames: core::ffi::c_int = 0;
    let mut extended_frame_count: core::ffi::c_int = init_gop_frames_for_tpl(
        cpi,
        frame_params,
        gf_group,
        &raw mut tpl_gf_group_frames,
        &raw mut pframe_qindex,
    );
    (*(*cpi).ppi).p_rc.base_layer_qp = pframe_qindex;
    av1_init_tpl_stats(tpl_data);
    if av1_use_tpl_for_extrc(&raw mut (*cpi).ext_ratectrl) {
        init_tpl_stats_before_propagation(
            &raw mut (*cm).mi_params,
            (*cpi).common.error,
            &raw mut (*cpi).extrc_tpl_gop_stats,
            tpl_data,
            tpl_gf_group_frames,
            (*cpi).common.width,
            (*cpi).common.height,
        );
    }
    let mut tpl_tmp_buffers: *mut TplBuffers = &raw mut (*cpi).td.tpl_tmp_buffers;
    if !tpl_alloc_temp_buffers(tpl_tmp_buffers, (*tpl_data).tpl_bsize_1d) {
        aom_internal_error(
            (*cpi).common.error,
            AOM_CODEC_MEM_ERROR,
            b"Error allocating tpl data\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    (*tpl_row_mt).sync_read_ptr = Some(
        av1_tpl_row_mt_sync_read_dummy
            as unsafe extern "C-unwind" fn(
                *mut AV1TplRowMultiThreadSync,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut AV1TplRowMultiThreadSync,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    (*tpl_row_mt).sync_write_ptr = Some(
        av1_tpl_row_mt_sync_write_dummy
            as unsafe extern "C-unwind" fn(
                *mut AV1TplRowMultiThreadSync,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
    )
        as Option<
            unsafe extern "C-unwind" fn(
                *mut AV1TplRowMultiThreadSync,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
            ) -> (),
        >;
    av1_setup_scale_factors_for_frame(
        &raw mut (*cm).sf_identity,
        (*cm).width,
        (*cm).height,
        (*cm).width,
        (*cm).height,
    );
    if (*frame_params).frame_type as core::ffi::c_int == KEY_FRAME as core::ffi::c_int {
        av1_init_mv_probs(cm as *mut AV1Common);
    }
    av1_fill_mv_costs(
        &raw mut (*(*cm).fc).nmvc,
        (*cm).features.cur_frame_force_integer_mv as core::ffi::c_int,
        (*cm).features.allow_high_precision_mv as core::ffi::c_int,
        (*cpi).td.mb.mv_costs,
    );
    let num_planes: core::ffi::c_int = if (*cpi).sf.tpl_sf.use_y_only_rate_distortion
        != 0
    {
        1 as core::ffi::c_int
    } else {
        av1_num_planes(cm) as core::ffi::c_int
    };
    let mut reduce_num_frames: core::ffi::c_int = ((*cpi).sf.tpl_sf.reduce_num_frames
        != 0
        && (*gf_group).update_type[(*cpi).gf_frame_index as usize] as core::ffi::c_int
            != KF_UPDATE as core::ffi::c_int
        && (*gf_group).max_layer_depth > 2 as core::ffi::c_int) as core::ffi::c_int;
    (*tpl_data).r0_adjust_factor = if reduce_num_frames != 0 { 1.6f64 } else { 1.0f64 };
    let mut frame_idx: core::ffi::c_int = (*cpi).gf_frame_index as core::ffi::c_int;
    while frame_idx < tpl_gf_group_frames {
        if !(skip_tpl_for_frame(
            gf_group,
            frame_idx,
            gop_eval,
            approx_gop_eval,
            reduce_num_frames,
        ) != 0)
        {
            init_mc_flow_dispenser(cpi, frame_idx, pframe_qindex);
            if (*mt_info).num_workers > 1 as core::ffi::c_int {
                (*tpl_row_mt).sync_read_ptr = Some(
                    av1_tpl_row_mt_sync_read
                        as unsafe extern "C-unwind" fn(
                            *mut AV1TplRowMultiThreadSync,
                            core::ffi::c_int,
                            core::ffi::c_int,
                        ) -> (),
                )
                    as Option<
                        unsafe extern "C-unwind" fn(
                            *mut AV1TplRowMultiThreadSync,
                            core::ffi::c_int,
                            core::ffi::c_int,
                        ) -> (),
                    >;
                (*tpl_row_mt).sync_write_ptr = Some(
                    av1_tpl_row_mt_sync_write
                        as unsafe extern "C-unwind" fn(
                            *mut AV1TplRowMultiThreadSync,
                            core::ffi::c_int,
                            core::ffi::c_int,
                            core::ffi::c_int,
                        ) -> (),
                )
                    as Option<
                        unsafe extern "C-unwind" fn(
                            *mut AV1TplRowMultiThreadSync,
                            core::ffi::c_int,
                            core::ffi::c_int,
                            core::ffi::c_int,
                        ) -> (),
                    >;
                av1_mc_flow_dispenser_mt(cpi);
            } else {
                mc_flow_dispenser(cpi);
            }
            aom_extend_frame_borders_c(
                (*((*tpl_data).tpl_frame).offset(frame_idx as isize)).rec_picture
                    as *mut yv12_buffer_config,
                num_planes,
            );
        }
        frame_idx += 1;
    }
    if av1_use_tpl_for_extrc(&raw mut (*cpi).ext_ratectrl) {
        trim_tpl_stats(
            (*cpi).common.error,
            &raw mut (*cpi).extrc_tpl_gop_stats,
            extended_frame_count,
        );
        let codec_status: aom_codec_err_t = av1_extrc_send_tpl_stats(
            &raw mut (*cpi).ext_ratectrl,
            &raw mut (*cpi).extrc_tpl_gop_stats,
        ) as aom_codec_err_t;
        if codec_status as core::ffi::c_uint
            != AOM_CODEC_OK as core::ffi::c_int as core::ffi::c_uint
        {
            aom_internal_error(
                (*cpi).common.error,
                codec_status,
                b"av1_extrc_send_tpl_stats() failed\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    let mut frame_idx_0: core::ffi::c_int = tpl_gf_group_frames - 1 as core::ffi::c_int;
    while frame_idx_0 >= (*cpi).gf_frame_index as core::ffi::c_int {
        if !(skip_tpl_for_frame(
            gf_group,
            frame_idx_0,
            gop_eval,
            approx_gop_eval,
            reduce_num_frames,
        ) != 0)
        {
            mc_flow_synthesizer(
                tpl_data,
                frame_idx_0,
                (*cm).mi_params.mi_rows,
                (*cm).mi_params.mi_cols,
            );
        }
        frame_idx_0 -= 1;
    }
    av1_configure_buffer_updates(
        cpi,
        &raw mut this_frame_params.refresh_frame,
        (*gf_group).update_type[(*cpi).gf_frame_index as usize],
        (*gf_group).update_type[(*cpi).gf_frame_index as usize],
        0 as core::ffi::c_int,
    );
    (*cm).current_frame.frame_type = (*frame_params).frame_type;
    (*cm).show_frame = (*frame_params).show_frame;
    tpl_dealloc_temp_buffers(tpl_tmp_buffers);
    if approx_gop_eval == 0 {
        (*tpl_data).ready = 1 as core::ffi::c_int;
    }
    if (*cpi).common.tiles.large_scale != 0 {
        return 0 as core::ffi::c_int;
    }
    if (*gf_group).max_layer_depth_allowed == 0 as core::ffi::c_int {
        return 1 as core::ffi::c_int;
    }
    if gop_eval == 0 {
        return 0 as core::ffi::c_int;
    }
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !((*gf_group).arf_index >= 0 as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"gf_group->arf_index >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                as *const core::ffi::c_char,
            2258 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 20],
                [core::ffi::c_char; 20],
            >(*b"av1_tpl_setup_stats\0"))
                .as_ptr(),
        );
    } else {};
    let mut beta: [core::ffi::c_double; 2] = [0.0f64, 0.];
    let frame_idx_0_0: core::ffi::c_int = (*gf_group).arf_index;
    let frame_idx_1: core::ffi::c_int = if (tpl_gf_group_frames - 1 as core::ffi::c_int)
        < (*gf_group).arf_index + 1 as core::ffi::c_int
    {
        tpl_gf_group_frames - 1 as core::ffi::c_int
    } else {
        (*gf_group).arf_index + 1 as core::ffi::c_int
    };
    beta[0 as core::ffi::c_int as usize] = get_frame_importance(tpl_data, frame_idx_0_0);
    beta[1 as core::ffi::c_int as usize] = get_frame_importance(tpl_data, frame_idx_1);
    return eval_gop_length(beta.as_mut_ptr(), gop_eval);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_tpl_rdmult_setup")]
pub unsafe extern "C-unwind" fn av1_tpl_rdmult_setup(mut cpi: *mut AV1_COMP) {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let tpl_idx: core::ffi::c_int = (*cpi).gf_frame_index as core::ffi::c_int;
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(!((*(*cpi).ppi).gf_group.size > 0 as core::ffi::c_int)
            || tpl_idx < (*(*cpi).ppi).gf_group.size)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(cpi->ppi->gf_group.size > 0, tpl_idx < cpi->ppi->gf_group.size)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                as *const core::ffi::c_char,
            2277 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 21],
                [core::ffi::c_char; 21],
            >(*b"av1_tpl_rdmult_setup\0"))
                .as_ptr(),
        );
    } else {};
    let tpl_data: *mut TplParams = &raw mut (*(*cpi).ppi).tpl_data;
    let tpl_frame: *const TplDepFrame = &raw mut *((*tpl_data).tpl_frame)
        .offset(tpl_idx as isize) as *mut TplDepFrame;
    if (*tpl_frame).is_valid == 0 {
        return;
    }
    let tpl_stats: *const TplDepStats = (*tpl_frame).tpl_stats_ptr;
    let tpl_stride: core::ffi::c_int = (*tpl_frame).stride;
    let mi_cols_sr: core::ffi::c_int = av1_pixels_to_mi((*cm).superres_upscaled_width)
        as core::ffi::c_int;
    let block_size: core::ffi::c_int = BLOCK_16X16 as core::ffi::c_int
        as core::ffi::c_int;
    let num_mi_w: core::ffi::c_int = mi_size_wide[block_size as usize]
        as core::ffi::c_int;
    let num_mi_h: core::ffi::c_int = mi_size_high[block_size as usize]
        as core::ffi::c_int;
    let num_cols: core::ffi::c_int = (mi_cols_sr + num_mi_w - 1 as core::ffi::c_int)
        / num_mi_w;
    let num_rows: core::ffi::c_int = ((*cm).mi_params.mi_rows + num_mi_h
        - 1 as core::ffi::c_int) / num_mi_h;
    let c: core::ffi::c_double = 1.2f64;
    let step: core::ffi::c_int = (1 as core::ffi::c_int)
        << (*tpl_data).tpl_stats_block_mis_log2 as core::ffi::c_int;
    let mut row: core::ffi::c_int = 0 as core::ffi::c_int;
    while row < num_rows {
        let mut col: core::ffi::c_int = 0 as core::ffi::c_int;
        while col < num_cols {
            let mut intra_cost: core::ffi::c_double = 0.0f64;
            let mut mc_dep_cost: core::ffi::c_double = 0.0f64;
            let mut mi_row: core::ffi::c_int = row * num_mi_h;
            while mi_row < (row + 1 as core::ffi::c_int) * num_mi_h {
                let mut mi_col: core::ffi::c_int = col * num_mi_w;
                while mi_col < (col + 1 as core::ffi::c_int) * num_mi_w {
                    if !(mi_row >= (*cm).mi_params.mi_rows || mi_col >= mi_cols_sr) {
                        let mut this_stats: *const TplDepStats = &*tpl_stats
                            .offset(
                                (av1_tpl_ptr_pos
                                    as unsafe extern "C-unwind" fn(
                                        core::ffi::c_int,
                                        core::ffi::c_int,
                                        core::ffi::c_int,
                                        uint8_t,
                                    ) -> core::ffi::c_int)(
                                    mi_row,
                                    mi_col,
                                    tpl_stride,
                                    (*tpl_data).tpl_stats_block_mis_log2,
                                ) as isize,
                            ) as *const TplDepStats;
                        let mut mc_dep_delta: int64_t = ((*this_stats).mc_dep_rate
                            * (*tpl_frame).base_rdmult as int64_t
                            + ((1 as core::ffi::c_int) << 9 as core::ffi::c_int
                                >> 1 as core::ffi::c_int) as int64_t
                            >> 9 as core::ffi::c_int)
                            + (*this_stats).mc_dep_dist
                                * ((1 as core::ffi::c_int) << RDDIV_BITS) as int64_t;
                        intra_cost
                            += ((*this_stats).recrf_dist << RDDIV_BITS)
                                as core::ffi::c_double;
                        mc_dep_cost
                            += ((*this_stats).recrf_dist << RDDIV_BITS)
                                as core::ffi::c_double
                                + mc_dep_delta as core::ffi::c_double;
                    }
                    mi_col += step;
                }
                mi_row += step;
            }
            let rk: core::ffi::c_double = intra_cost / mc_dep_cost;
            let index: core::ffi::c_int = row * num_cols + col;
            *((*cpi).tpl_rdmult_scaling_factors).offset(index as isize) = rk
                / (*cpi).rd.r0 + c;
            col += 1;
        }
        row += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_tpl_rdmult_setup_sb")]
pub unsafe extern "C-unwind" fn av1_tpl_rdmult_setup_sb(
    mut cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    mut sb_size: BLOCK_SIZE,
    mut mi_row: core::ffi::c_int,
    mut mi_col: core::ffi::c_int,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mut gf_group: *mut GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(!((*(*cpi).ppi).gf_group.size > 0 as core::ffi::c_int)
            || ((*cpi).gf_frame_index as core::ffi::c_int) < (*(*cpi).ppi).gf_group.size)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(cpi->ppi->gf_group.size > 0, cpi->gf_frame_index < cpi->ppi->gf_group.size)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tpl_model.c\0" as *const u8
                as *const core::ffi::c_char,
            2328 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 24],
                [core::ffi::c_char; 24],
            >(*b"av1_tpl_rdmult_setup_sb\0"))
                .as_ptr(),
        );
    } else {};
    let tpl_idx: core::ffi::c_int = (*cpi).gf_frame_index as core::ffi::c_int;
    let boost_index: core::ffi::c_int = if (15 as core::ffi::c_int)
        < (*(*cpi).ppi).p_rc.gfu_boost / 100 as core::ffi::c_int
    {
        15 as core::ffi::c_int
    } else {
        (*(*cpi).ppi).p_rc.gfu_boost / 100 as core::ffi::c_int
    };
    let layer_depth: core::ffi::c_int = if (*gf_group)
        .layer_depth[(*cpi).gf_frame_index as usize] < 6 as core::ffi::c_int
    {
        (*gf_group).layer_depth[(*cpi).gf_frame_index as usize]
    } else {
        6 as core::ffi::c_int
    };
    let frame_type: FRAME_TYPE = (*cm).current_frame.frame_type;
    if tpl_idx >= MAX_TPL_FRAME_IDX {
        return;
    }
    let mut tpl_frame: *mut TplDepFrame = &raw mut *((*(*cpi).ppi).tpl_data.tpl_frame)
        .offset(tpl_idx as isize) as *mut TplDepFrame;
    if (*tpl_frame).is_valid == 0 {
        return;
    }
    if is_frame_tpl_eligible(gf_group, (*cpi).gf_frame_index as uint8_t) == 0 {
        return;
    }
    if (*cpi).oxcf.q_cfg.aq_mode as core::ffi::c_int != NO_AQ as core::ffi::c_int {
        return;
    }
    let mi_col_sr: core::ffi::c_int = coded_to_superres_mi(
        mi_col,
        (*cm).superres_scale_denominator as core::ffi::c_int,
    ) as core::ffi::c_int;
    let mi_cols_sr: core::ffi::c_int = av1_pixels_to_mi((*cm).superres_upscaled_width)
        as core::ffi::c_int;
    let sb_mi_width_sr: core::ffi::c_int = coded_to_superres_mi(
        mi_size_wide[sb_size as usize] as core::ffi::c_int,
        (*cm).superres_scale_denominator as core::ffi::c_int,
    ) as core::ffi::c_int;
    let bsize_base: core::ffi::c_int = BLOCK_16X16 as core::ffi::c_int
        as core::ffi::c_int;
    let num_mi_w: core::ffi::c_int = mi_size_wide[bsize_base as usize]
        as core::ffi::c_int;
    let num_mi_h: core::ffi::c_int = mi_size_high[bsize_base as usize]
        as core::ffi::c_int;
    let num_cols: core::ffi::c_int = (mi_cols_sr + num_mi_w - 1 as core::ffi::c_int)
        / num_mi_w;
    let num_rows: core::ffi::c_int = ((*cm).mi_params.mi_rows + num_mi_h
        - 1 as core::ffi::c_int) / num_mi_h;
    let num_bcols: core::ffi::c_int = (sb_mi_width_sr + num_mi_w - 1 as core::ffi::c_int)
        / num_mi_w;
    let num_brows: core::ffi::c_int = (mi_size_high[sb_size as usize] as core::ffi::c_int
        + num_mi_h - 1 as core::ffi::c_int) / num_mi_h;
    let mut row: core::ffi::c_int = 0;
    let mut col: core::ffi::c_int = 0;
    let mut base_block_count: core::ffi::c_double = 0.0f64;
    let mut log_sum: core::ffi::c_double = 0.0f64;
    row = mi_row / num_mi_w;
    while row < num_rows && row < mi_row / num_mi_w + num_brows {
        col = mi_col_sr / num_mi_h;
        while col < num_cols && col < mi_col_sr / num_mi_h + num_bcols {
            let index: core::ffi::c_int = row * num_cols + col;
            log_sum += log(*((*cpi).tpl_rdmult_scaling_factors).offset(index as isize));
            base_block_count += 1.0f64;
            col += 1;
        }
        row += 1;
    }
    let mut quant_params: *const CommonQuantParams = &raw mut (*cm).quant_params;
    let orig_qindex_rdmult: core::ffi::c_int = (*quant_params).base_qindex
        + (*quant_params).y_dc_delta_q;
    let orig_rdmult: core::ffi::c_int = av1_compute_rd_mult(
        orig_qindex_rdmult,
        (*(*cm).seq_params).bit_depth,
        (*(*cpi).ppi).gf_group.update_type[(*cpi).gf_frame_index as usize],
        layer_depth,
        boost_index,
        frame_type,
        (*cpi).oxcf.q_cfg.use_fixed_qp_offsets,
        is_stat_consumption_stage(cpi),
        (*cpi).oxcf.tune_cfg.tuning,
        (*cpi).oxcf.mode,
    ) as core::ffi::c_int;
    let new_qindex_rdmult: core::ffi::c_int = (*quant_params).base_qindex
        + (*x).rdmult_delta_qindex + (*quant_params).y_dc_delta_q;
    let new_rdmult: core::ffi::c_int = av1_compute_rd_mult(
        new_qindex_rdmult,
        (*(*cm).seq_params).bit_depth,
        (*(*cpi).ppi).gf_group.update_type[(*cpi).gf_frame_index as usize],
        layer_depth,
        boost_index,
        frame_type,
        (*cpi).oxcf.q_cfg.use_fixed_qp_offsets,
        is_stat_consumption_stage(cpi),
        (*cpi).oxcf.tune_cfg.tuning,
        (*cpi).oxcf.mode,
    ) as core::ffi::c_int;
    let scaling_factor: core::ffi::c_double = new_rdmult as core::ffi::c_double
        / orig_rdmult as core::ffi::c_double;
    let mut scale_adj: core::ffi::c_double = log(scaling_factor)
        - log_sum / base_block_count;
    scale_adj = exp_bounded(scale_adj);
    row = mi_row / num_mi_w;
    while row < num_rows && row < mi_row / num_mi_w + num_brows {
        col = mi_col_sr / num_mi_h;
        while col < num_cols && col < mi_col_sr / num_mi_h + num_bcols {
            let index_0: core::ffi::c_int = row * num_cols + col;
            *((*(*cpi).ppi).tpl_sb_rdmult_scaling_factors).offset(index_0 as isize) = scale_adj
                * *((*cpi).tpl_rdmult_scaling_factors).offset(index_0 as isize);
            col += 1;
        }
        row += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_exponential_entropy")]
pub unsafe extern "C-unwind" fn av1_exponential_entropy(
    mut q_step: core::ffi::c_double,
    mut b: core::ffi::c_double,
) -> core::ffi::c_double {
    b = if b > 0.0000001f64 { b } else { 0.0000001f64 };
    let mut z: core::ffi::c_double = fmax(exp_bounded(-q_step / b), TPL_EPSILON);
    return -log2(1 as core::ffi::c_int as core::ffi::c_double - z)
        - z * log2(z) / (1 as core::ffi::c_int as core::ffi::c_double - z);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_laplace_entropy")]
pub unsafe extern "C-unwind" fn av1_laplace_entropy(
    mut q_step: core::ffi::c_double,
    mut b: core::ffi::c_double,
    mut zero_bin_ratio: core::ffi::c_double,
) -> core::ffi::c_double {
    b = if b > 0.0000001f64 { b } else { 0.0000001f64 };
    let mut z: core::ffi::c_double = fmax(
        exp_bounded(
            -zero_bin_ratio / 2 as core::ffi::c_int as core::ffi::c_double * q_step / b,
        ),
        TPL_EPSILON,
    );
    let mut h: core::ffi::c_double = av1_exponential_entropy(q_step, b);
    let mut r: core::ffi::c_double = -(1 as core::ffi::c_int as core::ffi::c_double - z)
        * log2(1 as core::ffi::c_int as core::ffi::c_double - z) - z * log2(z)
        + z * (h + 1 as core::ffi::c_int as core::ffi::c_double);
    return r;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_estimate_coeff_entropy")]
pub unsafe extern "C-unwind" fn av1_estimate_coeff_entropy(
    mut q_step: core::ffi::c_double,
    mut b: core::ffi::c_double,
    mut zero_bin_ratio: core::ffi::c_double,
    mut qcoeff: core::ffi::c_int,
) -> core::ffi::c_double {
    b = if b > 0.0000001f64 { b } else { 0.0000001f64 };
    let mut abs_qcoeff: core::ffi::c_int = abs(qcoeff);
    let mut z0: core::ffi::c_double = fmax(
        exp_bounded(
            -zero_bin_ratio / 2 as core::ffi::c_int as core::ffi::c_double * q_step / b,
        ),
        TPL_EPSILON,
    );
    if abs_qcoeff == 0 as core::ffi::c_int {
        let mut r: core::ffi::c_double = -log2(
            1 as core::ffi::c_int as core::ffi::c_double - z0,
        );
        return r;
    } else {
        let mut z: core::ffi::c_double = fmax(exp_bounded(-q_step / b), TPL_EPSILON);
        let mut r_0: core::ffi::c_double = 1 as core::ffi::c_int as core::ffi::c_double
            - log2(z0) - log2(1 as core::ffi::c_int as core::ffi::c_double - z)
            - (abs_qcoeff - 1 as core::ffi::c_int) as core::ffi::c_double * log2(z);
        return r_0;
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_tpl_get_qstep_ratio")]
pub unsafe extern "C-unwind" fn av1_tpl_get_qstep_ratio(
    mut tpl_data: *const TplParams,
    mut gf_frame_index: core::ffi::c_int,
) -> core::ffi::c_double {
    if av1_tpl_stats_ready(tpl_data, gf_frame_index) == 0 {
        return 1 as core::ffi::c_int as core::ffi::c_double;
    }
    let frame_importance: core::ffi::c_double = get_frame_importance(
        tpl_data,
        gf_frame_index,
    ) as core::ffi::c_double;
    return sqrt(1 as core::ffi::c_int as core::ffi::c_double / frame_importance);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_get_q_index_from_qstep_ratio")]
pub unsafe extern "C-unwind" fn av1_get_q_index_from_qstep_ratio(
    mut leaf_qindex: core::ffi::c_int,
    mut qstep_ratio: core::ffi::c_double,
    mut bit_depth: aom_bit_depth_t,
) -> core::ffi::c_int {
    let leaf_qstep: core::ffi::c_double = av1_dc_quant_QTX(
        leaf_qindex,
        0 as core::ffi::c_int,
        bit_depth,
    ) as core::ffi::c_double;
    let target_qstep: core::ffi::c_double = leaf_qstep * qstep_ratio;
    let mut qindex: core::ffi::c_int = leaf_qindex;
    if qstep_ratio < 1.0f64 {
        qindex = leaf_qindex;
        while qindex > 0 as core::ffi::c_int {
            let qstep: core::ffi::c_double = av1_dc_quant_QTX(
                qindex,
                0 as core::ffi::c_int,
                bit_depth,
            ) as core::ffi::c_double;
            if qstep <= target_qstep {
                break;
            }
            qindex -= 1;
        }
    } else {
        qindex = leaf_qindex;
        while qindex < MAXQ {
            let qstep_0: core::ffi::c_double = av1_dc_quant_QTX(
                qindex,
                0 as core::ffi::c_int,
                bit_depth,
            ) as core::ffi::c_double;
            if qstep_0 >= target_qstep {
                break;
            }
            qindex += 1;
        }
    }
    return qindex;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_tpl_get_q_index")]
pub unsafe extern "C-unwind" fn av1_tpl_get_q_index(
    mut tpl_data: *const TplParams,
    mut gf_frame_index: core::ffi::c_int,
    mut leaf_qindex: core::ffi::c_int,
    mut bit_depth: aom_bit_depth_t,
) -> core::ffi::c_int {
    let qstep_ratio: core::ffi::c_double = av1_tpl_get_qstep_ratio(
        tpl_data,
        gf_frame_index,
    ) as core::ffi::c_double;
    return av1_get_q_index_from_qstep_ratio(leaf_qindex, qstep_ratio, bit_depth);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_compute_mv_difference")]
pub unsafe extern "C-unwind" fn av1_compute_mv_difference(
    mut tpl_frame: *const TplDepFrame,
    mut row: core::ffi::c_int,
    mut col: core::ffi::c_int,
    mut step: core::ffi::c_int,
    mut tpl_stride: core::ffi::c_int,
    mut right_shift: core::ffi::c_int,
) -> int_mv {
    let mut tpl_stats: *const TplDepStats = &raw mut *((*tpl_frame).tpl_stats_ptr)
        .offset(
            (av1_tpl_ptr_pos
                as unsafe extern "C-unwind" fn(
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    uint8_t,
                ) -> core::ffi::c_int)(row, col, tpl_stride, right_shift as uint8_t)
                as isize,
        ) as *mut TplDepStats;
    let mut current_mv: int_mv = (*tpl_stats)
        .mv[(*tpl_stats).ref_frame_index[0 as core::ffi::c_int as usize] as usize];
    let mut current_mv_magnitude: core::ffi::c_int = abs(
        current_mv.as_mv.row as core::ffi::c_int,
    ) + abs(current_mv.as_mv.col as core::ffi::c_int);
    let mut up_error: core::ffi::c_int = INT_MAX;
    let mut up_mv_diff: int_mv = int_mv { as_int: 0 };
    if row - step >= 0 as core::ffi::c_int {
        tpl_stats = &raw mut *((*tpl_frame).tpl_stats_ptr)
            .offset(
                (av1_tpl_ptr_pos
                    as unsafe extern "C-unwind" fn(
                        core::ffi::c_int,
                        core::ffi::c_int,
                        core::ffi::c_int,
                        uint8_t,
                    ) -> core::ffi::c_int)(
                    row - step,
                    col,
                    tpl_stride,
                    right_shift as uint8_t,
                ) as isize,
            ) as *mut TplDepStats;
        up_mv_diff = (*tpl_stats)
            .mv[(*tpl_stats).ref_frame_index[0 as core::ffi::c_int as usize] as usize];
        up_mv_diff.as_mv.row = (current_mv.as_mv.row as core::ffi::c_int
            - up_mv_diff.as_mv.row as core::ffi::c_int) as int16_t;
        up_mv_diff.as_mv.col = (current_mv.as_mv.col as core::ffi::c_int
            - up_mv_diff.as_mv.col as core::ffi::c_int) as int16_t;
        up_error = abs(up_mv_diff.as_mv.row as core::ffi::c_int)
            + abs(up_mv_diff.as_mv.col as core::ffi::c_int);
    }
    let mut left_error: core::ffi::c_int = INT_MAX;
    let mut left_mv_diff: int_mv = int_mv { as_int: 0 };
    if col - step >= 0 as core::ffi::c_int {
        tpl_stats = &raw mut *((*tpl_frame).tpl_stats_ptr)
            .offset(
                (av1_tpl_ptr_pos
                    as unsafe extern "C-unwind" fn(
                        core::ffi::c_int,
                        core::ffi::c_int,
                        core::ffi::c_int,
                        uint8_t,
                    ) -> core::ffi::c_int)(
                    row,
                    col - step,
                    tpl_stride,
                    right_shift as uint8_t,
                ) as isize,
            ) as *mut TplDepStats;
        left_mv_diff = (*tpl_stats)
            .mv[(*tpl_stats).ref_frame_index[0 as core::ffi::c_int as usize] as usize];
        left_mv_diff.as_mv.row = (current_mv.as_mv.row as core::ffi::c_int
            - left_mv_diff.as_mv.row as core::ffi::c_int) as int16_t;
        left_mv_diff.as_mv.col = (current_mv.as_mv.col as core::ffi::c_int
            - left_mv_diff.as_mv.col as core::ffi::c_int) as int16_t;
        left_error = abs(left_mv_diff.as_mv.row as core::ffi::c_int)
            + abs(left_mv_diff.as_mv.col as core::ffi::c_int);
    }
    if up_error < left_error && up_error < current_mv_magnitude {
        return up_mv_diff
    } else if left_error < up_error && left_error < current_mv_magnitude {
        return left_mv_diff
    }
    return current_mv;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_tpl_compute_frame_mv_entropy")]
pub unsafe extern "C-unwind" fn av1_tpl_compute_frame_mv_entropy(
    mut tpl_frame: *const TplDepFrame,
    mut right_shift: uint8_t,
) -> core::ffi::c_double {
    if (*tpl_frame).is_valid == 0 {
        return 0 as core::ffi::c_int as core::ffi::c_double;
    }
    let mut count_row: [core::ffi::c_int; 500] = [0 as core::ffi::c_int; 500];
    let mut count_col: [core::ffi::c_int; 500] = [0 as core::ffi::c_int; 500];
    let mut n: core::ffi::c_int = 0 as core::ffi::c_int;
    let tpl_stride: core::ffi::c_int = (*tpl_frame).stride;
    let step: core::ffi::c_int = (1 as core::ffi::c_int)
        << right_shift as core::ffi::c_int;
    let mut row: core::ffi::c_int = 0 as core::ffi::c_int;
    while row < (*tpl_frame).mi_rows {
        let mut col: core::ffi::c_int = 0 as core::ffi::c_int;
        while col < (*tpl_frame).mi_cols {
            let mut mv: int_mv = av1_compute_mv_difference(
                tpl_frame,
                row,
                col,
                step,
                tpl_stride,
                right_shift as core::ffi::c_int,
            );
            count_row[clamp(
                mv.as_mv.row as core::ffi::c_int,
                0 as core::ffi::c_int,
                499 as core::ffi::c_int,
            ) as usize] += 1 as core::ffi::c_int;
            count_col[clamp(
                mv.as_mv.row as core::ffi::c_int,
                0 as core::ffi::c_int,
                499 as core::ffi::c_int,
            ) as usize] += 1 as core::ffi::c_int;
            n += 1 as core::ffi::c_int;
            col += step;
        }
        row += step;
    }
    let mut rate_row: core::ffi::c_double = 0 as core::ffi::c_int as core::ffi::c_double;
    let mut rate_col: core::ffi::c_double = 0 as core::ffi::c_int as core::ffi::c_double;
    let mut i: core::ffi::c_int = 0 as core::ffi::c_int;
    while i < 500 as core::ffi::c_int {
        if count_row[i as usize] != 0 as core::ffi::c_int {
            let mut p: core::ffi::c_double = count_row[i as usize] as core::ffi::c_double
                / n as core::ffi::c_double;
            rate_row += count_row[i as usize] as core::ffi::c_double * -log2(p);
        }
        if count_col[i as usize] != 0 as core::ffi::c_int {
            let mut p_0: core::ffi::c_double = count_col[i as usize]
                as core::ffi::c_double / n as core::ffi::c_double;
            rate_col += count_col[i as usize] as core::ffi::c_double * -log2(p_0);
        }
        i += 1;
    }
    return rate_row + rate_col;
}
pub const __INT_MAX__: core::ffi::c_int = 2147483647 as core::ffi::c_int;
pub const __DBL_MAX__: core::ffi::c_double = 1.7976931348623157e+308f64;
pub const DBL_MAX: core::ffi::c_double = __DBL_MAX__;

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
    fn qsort(
        base: *mut core::ffi::c_void,
        count: size_t,
        size: size_t,
        compare: Option<
            unsafe extern "C-unwind" fn(
                *const core::ffi::c_void,
                *const core::ffi::c_void,
            ) -> core::ffi::c_int,
        >,
    );
    fn pthread_mutex_lock(mutex: *mut pthread_mutex_t) -> core::ffi::c_int;
    fn pthread_mutex_unlock(mutex: *mut pthread_mutex_t) -> core::ffi::c_int;
    fn sqrt(x: core::ffi::c_double) -> core::ffi::c_double;
    fn pow(x: core::ffi::c_double, y: core::ffi::c_double) -> core::ffi::c_double;
    fn exp(x: core::ffi::c_double) -> core::ffi::c_double;
    fn log(x: core::ffi::c_double) -> core::ffi::c_double;
    fn log2(x: core::ffi::c_double) -> core::ffi::c_double;
    fn fmax(x: core::ffi::c_double, y: core::ffi::c_double) -> core::ffi::c_double;
}
