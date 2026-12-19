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

// Mechanically translated from upstream/aom/av1/encoder/palette.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.
extern "C-unwind" {
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_get_palette_cache")]
    fn av1_get_palette_cache(
        xd: *const MACROBLOCKD,
        plane: core::ffi::c_int,
        cache: *mut uint16_t,
    ) -> core::ffi::c_int;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_cost_color_map")]
    fn av1_cost_color_map(
        x: *const MACROBLOCK,
        plane: core::ffi::c_int,
        bsize: BLOCK_SIZE,
        tx_size: TX_SIZE,
        type_0: COLOR_MAP_TYPE,
    ) -> core::ffi::c_int;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_count_colors")]
    fn av1_count_colors(
        src: *const uint8_t,
        stride: core::ffi::c_int,
        rows: core::ffi::c_int,
        cols: core::ffi::c_int,
        val_count: *mut core::ffi::c_int,
        num_colors: *mut core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_count_colors_highbd")]
    fn av1_count_colors_highbd(
        src8: *const uint8_t,
        stride: core::ffi::c_int,
        rows: core::ffi::c_int,
        cols: core::ffi::c_int,
        bit_depth: core::ffi::c_int,
        val_count: *mut core::ffi::c_int,
        val_count_8bit: *mut core::ffi::c_int,
        num_color_bins: *mut core::ffi::c_int,
        num_colors: *mut core::ffi::c_int,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_pick_uniform_tx_size_type_yrd")]
    fn av1_pick_uniform_tx_size_type_yrd(
        cpi: *const AV1_COMP,
        x: *mut MACROBLOCK,
        rd_stats: *mut RD_STATS,
        bs: BLOCK_SIZE,
        ref_best_rd: int64_t,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_txfm_uvrd")]
    fn av1_txfm_uvrd(
        cpi: *const AV1_COMP,
        x: *mut MACROBLOCK,
        rd_stats: *mut RD_STATS,
        bsize: BLOCK_SIZE,
        ref_best_rd: int64_t,
    ) -> core::ffi::c_int;
}
#[repr(C)]
pub struct SB_FIRST_PASS_STATS([u8; 0], core::marker::PhantomData<(*mut u8, core::marker::PhantomPinned)>);
#[repr(C)]
pub struct AVxWorkerImpl([u8; 0], core::marker::PhantomData<(*mut u8, core::marker::PhantomPinned)>);
#[repr(C)]
pub struct aom_denoise_and_model_t([u8; 0], core::marker::PhantomData<(*mut u8, core::marker::PhantomPinned)>);
#[repr(C)]
pub struct EncWorkerData([u8; 0], core::marker::PhantomData<(*mut u8, core::marker::PhantomPinned)>);
pub type float_t = core::ffi::c_float;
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
pub type qm_val_t = uint8_t;
pub type tran_low_t = int32_t;
pub type C2RustUnnamed = core::ffi::c_uint;
pub const TX_INVALID: C2RustUnnamed = 255;
pub const TX_SIZES_LARGEST: C2RustUnnamed = 4;
pub const TX_SIZES: C2RustUnnamed = 5;
pub const TX_SIZES_ALL: C2RustUnnamed = 19;
pub const TX_64X16: C2RustUnnamed = 18;
pub const TX_16X64: C2RustUnnamed = 17;
pub const TX_32X8: C2RustUnnamed = 16;
pub const TX_8X32: C2RustUnnamed = 15;
pub const TX_16X4: C2RustUnnamed = 14;
pub const TX_4X16: C2RustUnnamed = 13;
pub const TX_64X32: C2RustUnnamed = 12;
pub const TX_32X64: C2RustUnnamed = 11;
pub const TX_32X16: C2RustUnnamed = 10;
pub const TX_16X32: C2RustUnnamed = 9;
pub const TX_16X8: C2RustUnnamed = 8;
pub const TX_8X16: C2RustUnnamed = 7;
pub const TX_8X4: C2RustUnnamed = 6;
pub const TX_4X8: C2RustUnnamed = 5;
pub const TX_64X64: C2RustUnnamed = 4;
pub const TX_32X32: C2RustUnnamed = 3;
pub const TX_16X16: C2RustUnnamed = 2;
pub const TX_8X8: C2RustUnnamed = 1;
pub const TX_4X4: C2RustUnnamed = 0;
pub type TX_SIZE = uint8_t;
pub type TX_TYPE = uint8_t;
pub type FILE = libc::FILE;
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
    pub data: C2RustUnnamed_0,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub union C2RustUnnamed_0 {
    pub frame: C2RustUnnamed_1,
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
pub struct C2RustUnnamed_1 {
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
pub type C2RustUnnamed_2 = core::ffi::c_uint;
pub const TX_MODES: C2RustUnnamed_2 = 3;
pub const TX_MODE_SELECT: C2RustUnnamed_2 = 2;
pub const TX_MODE_LARGEST: C2RustUnnamed_2 = 1;
pub const ONLY_4X4: C2RustUnnamed_2 = 0;
pub type TX_MODE = uint8_t;
pub type C2RustUnnamed_3 = core::ffi::c_uint;
pub const PLANE_TYPES: C2RustUnnamed_3 = 2;
pub const PLANE_TYPE_UV: C2RustUnnamed_3 = 1;
pub const PLANE_TYPE_Y: C2RustUnnamed_3 = 0;
pub type PLANE_TYPE = uint8_t;
pub type C2RustUnnamed_4 = core::ffi::c_uint;
pub const COLOR_MAP_TYPES: C2RustUnnamed_4 = 1;
pub const PALETTE_MAP: C2RustUnnamed_4 = 0;
pub type COLOR_MAP_TYPE = uint8_t;
pub type C2RustUnnamed_5 = core::ffi::c_uint;
pub const INTRA_INVALID: C2RustUnnamed_5 = 25;
pub const INTRA_MODES: C2RustUnnamed_5 = 13;
pub const INTER_MODE_END: C2RustUnnamed_5 = 25;
pub const INTER_MODE_START: C2RustUnnamed_5 = 13;
pub const COMP_INTER_MODE_NUM: C2RustUnnamed_5 = 8;
pub const COMP_INTER_MODE_END: C2RustUnnamed_5 = 25;
pub const COMP_INTER_MODE_START: C2RustUnnamed_5 = 17;
pub const SINGLE_INTER_MODE_NUM: C2RustUnnamed_5 = 4;
pub const SINGLE_INTER_MODE_END: C2RustUnnamed_5 = 17;
pub const SINGLE_INTER_MODE_START: C2RustUnnamed_5 = 13;
pub const INTRA_MODE_NUM: C2RustUnnamed_5 = 13;
pub const DIR_MODE_END: C2RustUnnamed_5 = 9;
pub const DIR_MODE_START: C2RustUnnamed_5 = 1;
pub const INTRA_MODE_END: C2RustUnnamed_5 = 13;
pub const INTRA_MODE_START: C2RustUnnamed_5 = 0;
pub const PRED_MODE_INVALID: C2RustUnnamed_5 = 25;
pub const MB_MODE_COUNT: C2RustUnnamed_5 = 25;
pub const NEW_NEWMV: C2RustUnnamed_5 = 24;
pub const GLOBAL_GLOBALMV: C2RustUnnamed_5 = 23;
pub const NEW_NEARMV: C2RustUnnamed_5 = 22;
pub const NEAR_NEWMV: C2RustUnnamed_5 = 21;
pub const NEW_NEARESTMV: C2RustUnnamed_5 = 20;
pub const NEAREST_NEWMV: C2RustUnnamed_5 = 19;
pub const NEAR_NEARMV: C2RustUnnamed_5 = 18;
pub const NEAREST_NEARESTMV: C2RustUnnamed_5 = 17;
pub const NEWMV: C2RustUnnamed_5 = 16;
pub const GLOBALMV: C2RustUnnamed_5 = 15;
pub const NEARMV: C2RustUnnamed_5 = 14;
pub const NEARESTMV: C2RustUnnamed_5 = 13;
pub const PAETH_PRED: C2RustUnnamed_5 = 12;
pub const SMOOTH_H_PRED: C2RustUnnamed_5 = 11;
pub const SMOOTH_V_PRED: C2RustUnnamed_5 = 10;
pub const SMOOTH_PRED: C2RustUnnamed_5 = 9;
pub const D67_PRED: C2RustUnnamed_5 = 8;
pub const D203_PRED: C2RustUnnamed_5 = 7;
pub const D157_PRED: C2RustUnnamed_5 = 6;
pub const D113_PRED: C2RustUnnamed_5 = 5;
pub const D135_PRED: C2RustUnnamed_5 = 4;
pub const D45_PRED: C2RustUnnamed_5 = 3;
pub const H_PRED: C2RustUnnamed_5 = 2;
pub const V_PRED: C2RustUnnamed_5 = 1;
pub const DC_PRED: C2RustUnnamed_5 = 0;
pub type PREDICTION_MODE = uint8_t;
pub type C2RustUnnamed_6 = core::ffi::c_uint;
pub const UV_MODE_INVALID: C2RustUnnamed_6 = 15;
pub const UV_INTRA_MODES: C2RustUnnamed_6 = 14;
pub const UV_CFL_PRED: C2RustUnnamed_6 = 13;
pub const UV_PAETH_PRED: C2RustUnnamed_6 = 12;
pub const UV_SMOOTH_H_PRED: C2RustUnnamed_6 = 11;
pub const UV_SMOOTH_V_PRED: C2RustUnnamed_6 = 10;
pub const UV_SMOOTH_PRED: C2RustUnnamed_6 = 9;
pub const UV_D67_PRED: C2RustUnnamed_6 = 8;
pub const UV_D203_PRED: C2RustUnnamed_6 = 7;
pub const UV_D157_PRED: C2RustUnnamed_6 = 6;
pub const UV_D113_PRED: C2RustUnnamed_6 = 5;
pub const UV_D135_PRED: C2RustUnnamed_6 = 4;
pub const UV_D45_PRED: C2RustUnnamed_6 = 3;
pub const UV_H_PRED: C2RustUnnamed_6 = 2;
pub const UV_V_PRED: C2RustUnnamed_6 = 1;
pub const UV_DC_PRED: C2RustUnnamed_6 = 0;
pub type UV_PREDICTION_MODE = uint8_t;
pub type C2RustUnnamed_7 = core::ffi::c_uint;
pub const MOTION_MODES: C2RustUnnamed_7 = 3;
pub const WARPED_CAUSAL: C2RustUnnamed_7 = 2;
pub const OBMC_CAUSAL: C2RustUnnamed_7 = 1;
pub const SIMPLE_TRANSLATION: C2RustUnnamed_7 = 0;
pub type MOTION_MODE = uint8_t;
pub type INTERINTRA_MODE = uint8_t;
pub type COMPOUND_TYPE = uint8_t;
pub type FILTER_INTRA_MODE = uint8_t;
pub type AV1_LEVEL = uint8_t;
pub type TXFM_CONTEXT = uint8_t;
pub type C2RustUnnamed_8 = core::ffi::c_int;
pub const SINGLE_REFS: C2RustUnnamed_8 = 7;
pub const BWD_REFS: C2RustUnnamed_8 = 3;
pub const FWD_REFS: C2RustUnnamed_8 = 4;
pub const INTER_REFS_PER_FRAME: C2RustUnnamed_8 = 7;
pub const EXTREF_FRAME: C2RustUnnamed_8 = 8;
pub const REF_FRAMES: C2RustUnnamed_8 = 8;
pub const ALTREF_FRAME: C2RustUnnamed_8 = 7;
pub const ALTREF2_FRAME: C2RustUnnamed_8 = 6;
pub const BWDREF_FRAME: C2RustUnnamed_8 = 5;
pub const GOLDEN_FRAME: C2RustUnnamed_8 = 4;
pub const LAST3_FRAME: C2RustUnnamed_8 = 3;
pub const LAST2_FRAME: C2RustUnnamed_8 = 2;
pub const LAST_FRAME: C2RustUnnamed_8 = 1;
pub const INTRA_FRAME: C2RustUnnamed_8 = 0;
pub const NONE_FRAME: C2RustUnnamed_8 = -1;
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
pub type pthread_mutex_t = crate::platform::pthread_mutex_t;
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
    pub c2rust_unnamed: C2RustUnnamed_19,
    pub c2rust_unnamed_0: C2RustUnnamed_17,
    pub c2rust_unnamed_1: C2RustUnnamed_15,
    pub c2rust_unnamed_2: C2RustUnnamed_13,
    pub c2rust_unnamed_3: C2RustUnnamed_11,
    pub c2rust_unnamed_4: C2RustUnnamed_9,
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
pub union C2RustUnnamed_9 {
    pub c2rust_unnamed: C2RustUnnamed_10,
    pub buffers: [*mut uint8_t; 3],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_10 {
    pub y_buffer: *mut uint8_t,
    pub u_buffer: *mut uint8_t,
    pub v_buffer: *mut uint8_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub union C2RustUnnamed_11 {
    pub c2rust_unnamed: C2RustUnnamed_12,
    pub strides: [core::ffi::c_int; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_12 {
    pub y_stride: core::ffi::c_int,
    pub uv_stride: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub union C2RustUnnamed_13 {
    pub c2rust_unnamed: C2RustUnnamed_14,
    pub crop_heights: [core::ffi::c_int; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_14 {
    pub y_crop_height: core::ffi::c_int,
    pub uv_crop_height: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub union C2RustUnnamed_15 {
    pub c2rust_unnamed: C2RustUnnamed_16,
    pub crop_widths: [core::ffi::c_int; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_16 {
    pub y_crop_width: core::ffi::c_int,
    pub uv_crop_width: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub union C2RustUnnamed_17 {
    pub c2rust_unnamed: C2RustUnnamed_18,
    pub heights: [core::ffi::c_int; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_18 {
    pub y_height: core::ffi::c_int,
    pub uv_height: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub union C2RustUnnamed_19 {
    pub c2rust_unnamed: C2RustUnnamed_20,
    pub widths: [core::ffi::c_int; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_20 {
    pub y_width: core::ffi::c_int,
    pub uv_width: core::ffi::c_int,
}
pub type YV12_BUFFER_CONFIG = yv12_buffer_config;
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
pub type pthread_cond_t = crate::platform::pthread_cond_t;
pub type C2RustUnnamed_21 = core::ffi::c_uint;
pub const TRANS_TYPES: C2RustUnnamed_21 = 4;
pub const AFFINE: C2RustUnnamed_21 = 3;
pub const ROTZOOM: C2RustUnnamed_21 = 2;
pub const TRANSLATION: C2RustUnnamed_21 = 1;
pub const IDENTITY: C2RustUnnamed_21 = 0;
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
pub type C2RustUnnamed_23 = core::ffi::c_uint;
pub const THR_INVALID: C2RustUnnamed_23 = 255;
pub const THR_INTER_MODE_END: C2RustUnnamed_23 = 156;
pub const THR_INTER_MODE_START: C2RustUnnamed_23 = 0;
pub const THR_MODE_END: C2RustUnnamed_23 = 169;
pub const THR_MODE_START: C2RustUnnamed_23 = 0;
pub const NUM_SINGLE_REF_MODES: C2RustUnnamed_23 = 28;
pub const SINGLE_REF_MODE_END: C2RustUnnamed_23 = 28;
pub const SINGLE_REF_MODE_START: C2RustUnnamed_23 = 0;
pub const MAX_MODES: C2RustUnnamed_23 = 169;
pub const THR_D45_PRED: C2RustUnnamed_23 = 168;
pub const THR_D113_PRED: C2RustUnnamed_23 = 167;
pub const THR_D67_PRED: C2RustUnnamed_23 = 166;
pub const THR_D157_PRED: C2RustUnnamed_23 = 165;
pub const THR_D203_PRED: C2RustUnnamed_23 = 164;
pub const THR_D135_PRED: C2RustUnnamed_23 = 163;
pub const THR_V_PRED: C2RustUnnamed_23 = 162;
pub const THR_H_PRED: C2RustUnnamed_23 = 161;
pub const THR_SMOOTH_H: C2RustUnnamed_23 = 160;
pub const THR_SMOOTH_V: C2RustUnnamed_23 = 159;
pub const THR_SMOOTH: C2RustUnnamed_23 = 158;
pub const THR_PAETH: C2RustUnnamed_23 = 157;
pub const THR_DC: C2RustUnnamed_23 = 156;
pub const THR_COMP_GLOBAL_GLOBALBA: C2RustUnnamed_23 = 155;
pub const THR_COMP_NEAR_NEWBA: C2RustUnnamed_23 = 154;
pub const THR_COMP_NEW_NEARBA: C2RustUnnamed_23 = 153;
pub const THR_COMP_NEAREST_NEWBA: C2RustUnnamed_23 = 152;
pub const THR_COMP_NEW_NEARESTBA: C2RustUnnamed_23 = 151;
pub const THR_COMP_NEW_NEWBA: C2RustUnnamed_23 = 150;
pub const THR_COMP_NEAR_NEARBA: C2RustUnnamed_23 = 149;
pub const THR_COMP_GLOBAL_GLOBALLG: C2RustUnnamed_23 = 148;
pub const THR_COMP_NEAR_NEWLG: C2RustUnnamed_23 = 147;
pub const THR_COMP_NEW_NEARLG: C2RustUnnamed_23 = 146;
pub const THR_COMP_NEAREST_NEWLG: C2RustUnnamed_23 = 145;
pub const THR_COMP_NEW_NEARESTLG: C2RustUnnamed_23 = 144;
pub const THR_COMP_NEW_NEWLG: C2RustUnnamed_23 = 143;
pub const THR_COMP_NEAR_NEARLG: C2RustUnnamed_23 = 142;
pub const THR_COMP_GLOBAL_GLOBALLL3: C2RustUnnamed_23 = 141;
pub const THR_COMP_NEAR_NEWLL3: C2RustUnnamed_23 = 140;
pub const THR_COMP_NEW_NEARLL3: C2RustUnnamed_23 = 139;
pub const THR_COMP_NEAREST_NEWLL3: C2RustUnnamed_23 = 138;
pub const THR_COMP_NEW_NEARESTLL3: C2RustUnnamed_23 = 137;
pub const THR_COMP_NEW_NEWLL3: C2RustUnnamed_23 = 136;
pub const THR_COMP_NEAR_NEARLL3: C2RustUnnamed_23 = 135;
pub const THR_COMP_GLOBAL_GLOBALLL2: C2RustUnnamed_23 = 134;
pub const THR_COMP_NEAR_NEWLL2: C2RustUnnamed_23 = 133;
pub const THR_COMP_NEW_NEARLL2: C2RustUnnamed_23 = 132;
pub const THR_COMP_NEAREST_NEWLL2: C2RustUnnamed_23 = 131;
pub const THR_COMP_NEW_NEARESTLL2: C2RustUnnamed_23 = 130;
pub const THR_COMP_NEW_NEWLL2: C2RustUnnamed_23 = 129;
pub const THR_COMP_NEAR_NEARLL2: C2RustUnnamed_23 = 128;
pub const THR_COMP_GLOBAL_GLOBALGA2: C2RustUnnamed_23 = 127;
pub const THR_COMP_NEAR_NEWGA2: C2RustUnnamed_23 = 126;
pub const THR_COMP_NEW_NEARGA2: C2RustUnnamed_23 = 125;
pub const THR_COMP_NEAREST_NEWGA2: C2RustUnnamed_23 = 124;
pub const THR_COMP_NEW_NEARESTGA2: C2RustUnnamed_23 = 123;
pub const THR_COMP_NEW_NEWGA2: C2RustUnnamed_23 = 122;
pub const THR_COMP_NEAR_NEARGA2: C2RustUnnamed_23 = 121;
pub const THR_COMP_GLOBAL_GLOBALL3A2: C2RustUnnamed_23 = 120;
pub const THR_COMP_NEAR_NEWL3A2: C2RustUnnamed_23 = 119;
pub const THR_COMP_NEW_NEARL3A2: C2RustUnnamed_23 = 118;
pub const THR_COMP_NEAREST_NEWL3A2: C2RustUnnamed_23 = 117;
pub const THR_COMP_NEW_NEARESTL3A2: C2RustUnnamed_23 = 116;
pub const THR_COMP_NEW_NEWL3A2: C2RustUnnamed_23 = 115;
pub const THR_COMP_NEAR_NEARL3A2: C2RustUnnamed_23 = 114;
pub const THR_COMP_GLOBAL_GLOBALL2A2: C2RustUnnamed_23 = 113;
pub const THR_COMP_NEAR_NEWL2A2: C2RustUnnamed_23 = 112;
pub const THR_COMP_NEW_NEARL2A2: C2RustUnnamed_23 = 111;
pub const THR_COMP_NEAREST_NEWL2A2: C2RustUnnamed_23 = 110;
pub const THR_COMP_NEW_NEARESTL2A2: C2RustUnnamed_23 = 109;
pub const THR_COMP_NEW_NEWL2A2: C2RustUnnamed_23 = 108;
pub const THR_COMP_NEAR_NEARL2A2: C2RustUnnamed_23 = 107;
pub const THR_COMP_GLOBAL_GLOBALLA2: C2RustUnnamed_23 = 106;
pub const THR_COMP_NEAR_NEWLA2: C2RustUnnamed_23 = 105;
pub const THR_COMP_NEW_NEARLA2: C2RustUnnamed_23 = 104;
pub const THR_COMP_NEAREST_NEWLA2: C2RustUnnamed_23 = 103;
pub const THR_COMP_NEW_NEARESTLA2: C2RustUnnamed_23 = 102;
pub const THR_COMP_NEW_NEWLA2: C2RustUnnamed_23 = 101;
pub const THR_COMP_NEAR_NEARLA2: C2RustUnnamed_23 = 100;
pub const THR_COMP_GLOBAL_GLOBALGB: C2RustUnnamed_23 = 99;
pub const THR_COMP_NEAR_NEWGB: C2RustUnnamed_23 = 98;
pub const THR_COMP_NEW_NEARGB: C2RustUnnamed_23 = 97;
pub const THR_COMP_NEAREST_NEWGB: C2RustUnnamed_23 = 96;
pub const THR_COMP_NEW_NEARESTGB: C2RustUnnamed_23 = 95;
pub const THR_COMP_NEW_NEWGB: C2RustUnnamed_23 = 94;
pub const THR_COMP_NEAR_NEARGB: C2RustUnnamed_23 = 93;
pub const THR_COMP_GLOBAL_GLOBALL3B: C2RustUnnamed_23 = 92;
pub const THR_COMP_NEAR_NEWL3B: C2RustUnnamed_23 = 91;
pub const THR_COMP_NEW_NEARL3B: C2RustUnnamed_23 = 90;
pub const THR_COMP_NEAREST_NEWL3B: C2RustUnnamed_23 = 89;
pub const THR_COMP_NEW_NEARESTL3B: C2RustUnnamed_23 = 88;
pub const THR_COMP_NEW_NEWL3B: C2RustUnnamed_23 = 87;
pub const THR_COMP_NEAR_NEARL3B: C2RustUnnamed_23 = 86;
pub const THR_COMP_GLOBAL_GLOBALL2B: C2RustUnnamed_23 = 85;
pub const THR_COMP_NEAR_NEWL2B: C2RustUnnamed_23 = 84;
pub const THR_COMP_NEW_NEARL2B: C2RustUnnamed_23 = 83;
pub const THR_COMP_NEAREST_NEWL2B: C2RustUnnamed_23 = 82;
pub const THR_COMP_NEW_NEARESTL2B: C2RustUnnamed_23 = 81;
pub const THR_COMP_NEW_NEWL2B: C2RustUnnamed_23 = 80;
pub const THR_COMP_NEAR_NEARL2B: C2RustUnnamed_23 = 79;
pub const THR_COMP_GLOBAL_GLOBALGA: C2RustUnnamed_23 = 78;
pub const THR_COMP_NEAR_NEWGA: C2RustUnnamed_23 = 77;
pub const THR_COMP_NEW_NEARGA: C2RustUnnamed_23 = 76;
pub const THR_COMP_NEAREST_NEWGA: C2RustUnnamed_23 = 75;
pub const THR_COMP_NEW_NEARESTGA: C2RustUnnamed_23 = 74;
pub const THR_COMP_NEW_NEWGA: C2RustUnnamed_23 = 73;
pub const THR_COMP_NEAR_NEARGA: C2RustUnnamed_23 = 72;
pub const THR_COMP_GLOBAL_GLOBALL3A: C2RustUnnamed_23 = 71;
pub const THR_COMP_NEAR_NEWL3A: C2RustUnnamed_23 = 70;
pub const THR_COMP_NEW_NEARL3A: C2RustUnnamed_23 = 69;
pub const THR_COMP_NEAREST_NEWL3A: C2RustUnnamed_23 = 68;
pub const THR_COMP_NEW_NEARESTL3A: C2RustUnnamed_23 = 67;
pub const THR_COMP_NEW_NEWL3A: C2RustUnnamed_23 = 66;
pub const THR_COMP_NEAR_NEARL3A: C2RustUnnamed_23 = 65;
pub const THR_COMP_GLOBAL_GLOBALL2A: C2RustUnnamed_23 = 64;
pub const THR_COMP_NEAR_NEWL2A: C2RustUnnamed_23 = 63;
pub const THR_COMP_NEW_NEARL2A: C2RustUnnamed_23 = 62;
pub const THR_COMP_NEAREST_NEWL2A: C2RustUnnamed_23 = 61;
pub const THR_COMP_NEW_NEARESTL2A: C2RustUnnamed_23 = 60;
pub const THR_COMP_NEW_NEWL2A: C2RustUnnamed_23 = 59;
pub const THR_COMP_NEAR_NEARL2A: C2RustUnnamed_23 = 58;
pub const THR_COMP_GLOBAL_GLOBALLA: C2RustUnnamed_23 = 57;
pub const THR_COMP_NEAR_NEWLA: C2RustUnnamed_23 = 56;
pub const THR_COMP_NEW_NEARLA: C2RustUnnamed_23 = 55;
pub const THR_COMP_NEAREST_NEWLA: C2RustUnnamed_23 = 54;
pub const THR_COMP_NEW_NEARESTLA: C2RustUnnamed_23 = 53;
pub const THR_COMP_NEW_NEWLA: C2RustUnnamed_23 = 52;
pub const THR_COMP_NEAR_NEARLA: C2RustUnnamed_23 = 51;
pub const THR_COMP_GLOBAL_GLOBALLB: C2RustUnnamed_23 = 50;
pub const THR_COMP_NEAR_NEWLB: C2RustUnnamed_23 = 49;
pub const THR_COMP_NEW_NEARLB: C2RustUnnamed_23 = 48;
pub const THR_COMP_NEAREST_NEWLB: C2RustUnnamed_23 = 47;
pub const THR_COMP_NEW_NEARESTLB: C2RustUnnamed_23 = 46;
pub const THR_COMP_NEW_NEWLB: C2RustUnnamed_23 = 45;
pub const THR_COMP_NEAR_NEARLB: C2RustUnnamed_23 = 44;
pub const THR_COMP_NEAREST_NEARESTBA: C2RustUnnamed_23 = 43;
pub const THR_COMP_NEAREST_NEARESTLG: C2RustUnnamed_23 = 42;
pub const THR_COMP_NEAREST_NEARESTLL3: C2RustUnnamed_23 = 41;
pub const THR_COMP_NEAREST_NEARESTLL2: C2RustUnnamed_23 = 40;
pub const THR_COMP_NEAREST_NEARESTGA2: C2RustUnnamed_23 = 39;
pub const THR_COMP_NEAREST_NEARESTL3A2: C2RustUnnamed_23 = 38;
pub const THR_COMP_NEAREST_NEARESTL2A2: C2RustUnnamed_23 = 37;
pub const THR_COMP_NEAREST_NEARESTLA2: C2RustUnnamed_23 = 36;
pub const THR_COMP_NEAREST_NEARESTGB: C2RustUnnamed_23 = 35;
pub const THR_COMP_NEAREST_NEARESTL3B: C2RustUnnamed_23 = 34;
pub const THR_COMP_NEAREST_NEARESTL2B: C2RustUnnamed_23 = 33;
pub const THR_COMP_NEAREST_NEARESTLB: C2RustUnnamed_23 = 32;
pub const THR_COMP_NEAREST_NEARESTGA: C2RustUnnamed_23 = 31;
pub const THR_COMP_NEAREST_NEARESTL3A: C2RustUnnamed_23 = 30;
pub const THR_COMP_NEAREST_NEARESTL2A: C2RustUnnamed_23 = 29;
pub const THR_COMP_NEAREST_NEARESTLA: C2RustUnnamed_23 = 28;
pub const THR_GLOBALG: C2RustUnnamed_23 = 27;
pub const THR_GLOBALA: C2RustUnnamed_23 = 26;
pub const THR_GLOBALA2: C2RustUnnamed_23 = 25;
pub const THR_GLOBALB: C2RustUnnamed_23 = 24;
pub const THR_GLOBALL3: C2RustUnnamed_23 = 23;
pub const THR_GLOBALL2: C2RustUnnamed_23 = 22;
pub const THR_GLOBALMV: C2RustUnnamed_23 = 21;
pub const THR_NEARG: C2RustUnnamed_23 = 20;
pub const THR_NEARA: C2RustUnnamed_23 = 19;
pub const THR_NEARA2: C2RustUnnamed_23 = 18;
pub const THR_NEARB: C2RustUnnamed_23 = 17;
pub const THR_NEARL3: C2RustUnnamed_23 = 16;
pub const THR_NEARL2: C2RustUnnamed_23 = 15;
pub const THR_NEARMV: C2RustUnnamed_23 = 14;
pub const THR_NEWG: C2RustUnnamed_23 = 13;
pub const THR_NEWA: C2RustUnnamed_23 = 12;
pub const THR_NEWA2: C2RustUnnamed_23 = 11;
pub const THR_NEWB: C2RustUnnamed_23 = 10;
pub const THR_NEWL3: C2RustUnnamed_23 = 9;
pub const THR_NEWL2: C2RustUnnamed_23 = 8;
pub const THR_NEWMV: C2RustUnnamed_23 = 7;
pub const THR_NEARESTG: C2RustUnnamed_23 = 6;
pub const THR_NEARESTA: C2RustUnnamed_23 = 5;
pub const THR_NEARESTA2: C2RustUnnamed_23 = 4;
pub const THR_NEARESTB: C2RustUnnamed_23 = 3;
pub const THR_NEARESTL3: C2RustUnnamed_23 = 2;
pub const THR_NEARESTL2: C2RustUnnamed_23 = 1;
pub const THR_NEARESTMV: C2RustUnnamed_23 = 0;
pub type MODE = uint8_t;
pub type SEARCH_METHODS = uint8_t;
pub type WARP_SEARCH_METHOD = uint8_t;
pub type MACROBLOCK = macroblock;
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
pub struct FRAME_COUNTS {
    pub switchable_interp: [[core::ffi::c_uint; 3]; 16],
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
pub const MULTI_WINNER_MODE_LEVELS: C2RustUnnamed_24 = 3;
pub const MULTI_WINNER_MODE_DEFAULT: C2RustUnnamed_24 = 2;
pub const MULTI_WINNER_MODE_FAST: C2RustUnnamed_24 = 1;
pub const MULTI_WINNER_MODE_OFF: C2RustUnnamed_24 = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct MODE_DEFINITION {
    pub mode: PREDICTION_MODE,
    pub ref_frame: [MV_REFERENCE_FRAME; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct ColorCount {
    pub index: core::ffi::c_int,
    pub count: core::ffi::c_int,
}
pub const NULL: *mut core::ffi::c_void = 0 as *mut core::ffi::c_void;
pub const INT64_MAX: core::ffi::c_longlong = 9223372036854775807
    as core::ffi::c_longlong;
#[inline]
unsafe extern "C-unwind" fn clip_pixel(mut val: core::ffi::c_int) -> uint8_t {
    return (if val > 255 as core::ffi::c_int {
        255 as core::ffi::c_int
    } else if val < 0 as core::ffi::c_int {
        0 as core::ffi::c_int
    } else {
        val
    }) as uint8_t;
}
#[inline]
unsafe extern "C-unwind" fn clamp(
    mut value: core::ffi::c_int,
    mut low: core::ffi::c_int,
    mut high: core::ffi::c_int,
) -> core::ffi::c_int {
    return if value < low { low } else if value > high { high } else { value };
}
#[inline]
unsafe extern "C-unwind" fn clip_pixel_highbd(
    mut val: core::ffi::c_int,
    mut bd: core::ffi::c_int,
) -> uint16_t {
    match bd {
        10 => {
            return clamp(val, 0 as core::ffi::c_int, 1023 as core::ffi::c_int)
                as uint16_t;
        }
        12 => {
            return clamp(val, 0 as core::ffi::c_int, 4095 as core::ffi::c_int)
                as uint16_t;
        }
        8 | _ => {
            return clamp(val, 0 as core::ffi::c_int, 255 as core::ffi::c_int) as uint16_t;
        }
    };
}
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
#[inline]
unsafe extern "C-unwind" fn aom_ceil_log2(mut n: core::ffi::c_int) -> core::ffi::c_int {
    if n < 2 as core::ffi::c_int {
        return 0 as core::ffi::c_int;
    }
    return get_msb((n - 1 as core::ffi::c_int) as core::ffi::c_uint)
        + 1 as core::ffi::c_int;
}
pub const AOM_PLANE_Y: core::ffi::c_int = 0 as core::ffi::c_int;
pub const PALETTE_MAX_SIZE: core::ffi::c_int = 8 as core::ffi::c_int;
pub const PALETTE_MIN_SIZE: core::ffi::c_int = 2 as core::ffi::c_int;
pub const MAX_ANGLE_DELTA: core::ffi::c_int = 3 as core::ffi::c_int;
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
static mut sub_tx_size_map: [TX_SIZE; 19] = [
    TX_4X4 as core::ffi::c_int as TX_SIZE,
    TX_4X4 as core::ffi::c_int as TX_SIZE,
    TX_8X8 as core::ffi::c_int as TX_SIZE,
    TX_16X16 as core::ffi::c_int as TX_SIZE,
    TX_32X32 as core::ffi::c_int as TX_SIZE,
    TX_4X4 as core::ffi::c_int as TX_SIZE,
    TX_4X4 as core::ffi::c_int as TX_SIZE,
    TX_8X8 as core::ffi::c_int as TX_SIZE,
    TX_8X8 as core::ffi::c_int as TX_SIZE,
    TX_16X16 as core::ffi::c_int as TX_SIZE,
    TX_16X16 as core::ffi::c_int as TX_SIZE,
    TX_32X32 as core::ffi::c_int as TX_SIZE,
    TX_32X32 as core::ffi::c_int as TX_SIZE,
    TX_4X8 as core::ffi::c_int as TX_SIZE,
    TX_8X4 as core::ffi::c_int as TX_SIZE,
    TX_8X16 as core::ffi::c_int as TX_SIZE,
    TX_16X8 as core::ffi::c_int as TX_SIZE,
    TX_16X32 as core::ffi::c_int as TX_SIZE,
    TX_32X16 as core::ffi::c_int as TX_SIZE,
];
static mut tx_size_wide: [core::ffi::c_int; 19] = [
    4 as core::ffi::c_int,
    8 as core::ffi::c_int,
    16 as core::ffi::c_int,
    32 as core::ffi::c_int,
    64 as core::ffi::c_int,
    4 as core::ffi::c_int,
    8 as core::ffi::c_int,
    8 as core::ffi::c_int,
    16 as core::ffi::c_int,
    16 as core::ffi::c_int,
    32 as core::ffi::c_int,
    32 as core::ffi::c_int,
    64 as core::ffi::c_int,
    4 as core::ffi::c_int,
    16 as core::ffi::c_int,
    8 as core::ffi::c_int,
    32 as core::ffi::c_int,
    16 as core::ffi::c_int,
    64 as core::ffi::c_int,
];
static mut tx_size_high: [core::ffi::c_int; 19] = [
    4 as core::ffi::c_int,
    8 as core::ffi::c_int,
    16 as core::ffi::c_int,
    32 as core::ffi::c_int,
    64 as core::ffi::c_int,
    8 as core::ffi::c_int,
    4 as core::ffi::c_int,
    16 as core::ffi::c_int,
    8 as core::ffi::c_int,
    32 as core::ffi::c_int,
    16 as core::ffi::c_int,
    64 as core::ffi::c_int,
    32 as core::ffi::c_int,
    16 as core::ffi::c_int,
    4 as core::ffi::c_int,
    32 as core::ffi::c_int,
    8 as core::ffi::c_int,
    64 as core::ffi::c_int,
    16 as core::ffi::c_int,
];
#[inline]
unsafe extern "C-unwind" fn get_unsigned_bits(
    mut num_values: core::ffi::c_uint,
) -> core::ffi::c_int {
    return if num_values > 0 as core::ffi::c_uint {
        get_msb(num_values) + 1 as core::ffi::c_int
    } else {
        0 as core::ffi::c_int
    };
}
pub const MAX_PALETTE_BLOCK_WIDTH: core::ffi::c_int = 64 as core::ffi::c_int;
pub const MAX_PALETTE_BLOCK_HEIGHT: core::ffi::c_int = 64 as core::ffi::c_int;
#[inline]
unsafe extern "C-unwind" fn is_intrabc_block(
    mut mbmi: *const MB_MODE_INFO,
) -> core::ffi::c_int {
    return (*mbmi).use_intrabc() as core::ffi::c_int;
}
#[inline]
unsafe extern "C-unwind" fn get_uv_mode(mut mode: UV_PREDICTION_MODE) -> PREDICTION_MODE {
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !((mode as core::ffi::c_int) < UV_INTRA_MODES as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"mode < UV_INTRA_MODES\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8
                as *const core::ffi::c_char,
            350 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 12],
                [core::ffi::c_char; 12],
            >(*b"get_uv_mode\0"))
                .as_ptr(),
        );
    } else {};
    static mut uv2y: [PREDICTION_MODE; 16] = [
        DC_PRED as core::ffi::c_int as PREDICTION_MODE,
        V_PRED as core::ffi::c_int as PREDICTION_MODE,
        H_PRED as core::ffi::c_int as PREDICTION_MODE,
        D45_PRED as core::ffi::c_int as PREDICTION_MODE,
        D135_PRED as core::ffi::c_int as PREDICTION_MODE,
        D113_PRED as core::ffi::c_int as PREDICTION_MODE,
        D157_PRED as core::ffi::c_int as PREDICTION_MODE,
        D203_PRED as core::ffi::c_int as PREDICTION_MODE,
        D67_PRED as core::ffi::c_int as PREDICTION_MODE,
        SMOOTH_PRED as core::ffi::c_int as PREDICTION_MODE,
        SMOOTH_V_PRED as core::ffi::c_int as PREDICTION_MODE,
        SMOOTH_H_PRED as core::ffi::c_int as PREDICTION_MODE,
        PAETH_PRED as core::ffi::c_int as PREDICTION_MODE,
        DC_PRED as core::ffi::c_int as PREDICTION_MODE,
        INTRA_INVALID as core::ffi::c_int as PREDICTION_MODE,
        INTRA_INVALID as core::ffi::c_int as PREDICTION_MODE,
    ];
    return uv2y[mode as usize];
}
#[inline]
unsafe extern "C-unwind" fn is_inter_block(mut mbmi: *const MB_MODE_INFO) -> core::ffi::c_int {
    return (is_intrabc_block(mbmi) != 0
        || (*mbmi).ref_frame[0 as core::ffi::c_int as usize] as core::ffi::c_int
            > INTRA_FRAME as core::ffi::c_int) as core::ffi::c_int;
}
#[inline]
unsafe extern "C-unwind" fn has_second_ref(mut mbmi: *const MB_MODE_INFO) -> core::ffi::c_int {
    return ((*mbmi).ref_frame[1 as core::ffi::c_int as usize] as core::ffi::c_int
        > INTRA_FRAME as core::ffi::c_int) as core::ffi::c_int;
}
#[inline]
unsafe extern "C-unwind" fn is_global_mv_block(
    mbmi: *const MB_MODE_INFO,
    mut type_0: TransformationType,
) -> core::ffi::c_int {
    let mode: PREDICTION_MODE = (*mbmi).mode;
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    let block_size_allowed: core::ffi::c_int = ((if (block_size_wide[bsize as usize]
        as core::ffi::c_int) < block_size_high[bsize as usize] as core::ffi::c_int
    {
        block_size_wide[bsize as usize] as core::ffi::c_int
    } else {
        block_size_high[bsize as usize] as core::ffi::c_int
    }) >= 8 as core::ffi::c_int) as core::ffi::c_int;
    return ((mode as core::ffi::c_int == GLOBALMV as core::ffi::c_int
        || mode as core::ffi::c_int == GLOBAL_GLOBALMV as core::ffi::c_int)
        && type_0 as core::ffi::c_int > TRANSLATION as core::ffi::c_int
        && block_size_allowed != 0) as core::ffi::c_int;
}
#[inline]
unsafe extern "C-unwind" fn block_signals_txsize(mut bsize: BLOCK_SIZE) -> core::ffi::c_int {
    return (bsize as core::ffi::c_int > BLOCK_4X4 as core::ffi::c_int)
        as core::ffi::c_int;
}
#[inline]
unsafe extern "C-unwind" fn bsize_to_tx_size_cat(mut bsize: BLOCK_SIZE) -> core::ffi::c_int {
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !((bsize as core::ffi::c_int) < BLOCK_SIZES_ALL as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8
                as *const core::ffi::c_char,
            1350 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 21],
                [core::ffi::c_char; 21],
            >(*b"bsize_to_tx_size_cat\0"))
                .as_ptr(),
        );
    } else {};
    static mut bsize_to_tx_size_depth_table: [uint8_t; 22] = [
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
        4 as core::ffi::c_int as uint8_t,
        4 as core::ffi::c_int as uint8_t,
        4 as core::ffi::c_int as uint8_t,
        2 as core::ffi::c_int as uint8_t,
        2 as core::ffi::c_int as uint8_t,
        3 as core::ffi::c_int as uint8_t,
        3 as core::ffi::c_int as uint8_t,
        4 as core::ffi::c_int as uint8_t,
        4 as core::ffi::c_int as uint8_t,
    ];
    let depth: core::ffi::c_int = bsize_to_tx_size_depth_table[bsize as usize]
        as core::ffi::c_int;
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(depth
            <= TX_SIZES as core::ffi::c_int
                - (TX_4X4 as core::ffi::c_int + 1 as core::ffi::c_int))
    {
        crate::platform::ferrisma_assert_fail(
            b"depth <= MAX_TX_CATS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8
                as *const core::ffi::c_char,
            1355 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 21],
                [core::ffi::c_char; 21],
            >(*b"bsize_to_tx_size_cat\0"))
                .as_ptr(),
        );
    } else {};
    return depth - 1 as core::ffi::c_int;
}
#[inline]
unsafe extern "C-unwind" fn av1_allow_palette(
    mut allow_screen_content_tools: core::ffi::c_int,
    mut sb_type: BLOCK_SIZE,
) -> core::ffi::c_int {
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !((sb_type as core::ffi::c_int) < BLOCK_SIZES_ALL as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"sb_type < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8
                as *const core::ffi::c_char,
            1505 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 18],
                [core::ffi::c_char; 18],
            >(*b"av1_allow_palette\0"))
                .as_ptr(),
        );
    } else {};
    return (allow_screen_content_tools != 0
        && block_size_wide[sb_type as usize] as core::ffi::c_int
            <= MAX_PALETTE_BLOCK_WIDTH
        && block_size_high[sb_type as usize] as core::ffi::c_int
            <= MAX_PALETTE_BLOCK_HEIGHT
        && sb_type as core::ffi::c_int >= BLOCK_8X8 as core::ffi::c_int)
        as core::ffi::c_int;
}
#[inline]
unsafe extern "C-unwind" fn av1_get_block_dimensions(
    mut bsize: BLOCK_SIZE,
    mut plane: core::ffi::c_int,
    mut xd: *const MACROBLOCKD,
    mut width: *mut core::ffi::c_int,
    mut height: *mut core::ffi::c_int,
    mut rows_within_bounds: *mut core::ffi::c_int,
    mut cols_within_bounds: *mut core::ffi::c_int,
) {
    let block_height: core::ffi::c_int = block_size_high[bsize as usize]
        as core::ffi::c_int;
    let block_width: core::ffi::c_int = block_size_wide[bsize as usize]
        as core::ffi::c_int;
    let block_rows: core::ffi::c_int = if (*xd).mb_to_bottom_edge
        >= 0 as core::ffi::c_int
    {
        block_height
    } else {
        ((*xd).mb_to_bottom_edge >> 3 as core::ffi::c_int) + block_height
    };
    let block_cols: core::ffi::c_int = if (*xd).mb_to_right_edge >= 0 as core::ffi::c_int
    {
        block_width
    } else {
        ((*xd).mb_to_right_edge >> 3 as core::ffi::c_int) + block_width
    };
    let pd: *const macroblockd_plane = &*((*xd).plane).as_ptr().offset(plane as isize)
        as *const macroblockd_plane;
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(!(plane == PLANE_TYPE_Y as core::ffi::c_int)
            || (*pd).subsampling_x == 0 as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(plane == PLANE_TYPE_Y, pd->subsampling_x == 0)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8
                as *const core::ffi::c_char,
            1531 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 25],
                [core::ffi::c_char; 25],
            >(*b"av1_get_block_dimensions\0"))
                .as_ptr(),
        );
    } else {};
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(!(plane == PLANE_TYPE_Y as core::ffi::c_int)
            || (*pd).subsampling_y == 0 as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(plane == PLANE_TYPE_Y, pd->subsampling_y == 0)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8
                as *const core::ffi::c_char,
            1532 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 25],
                [core::ffi::c_char; 25],
            >(*b"av1_get_block_dimensions\0"))
                .as_ptr(),
        );
    } else {};
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(block_width >= block_cols)
    {
        crate::platform::ferrisma_assert_fail(
            b"block_width >= block_cols\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8
                as *const core::ffi::c_char,
            1533 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 25],
                [core::ffi::c_char; 25],
            >(*b"av1_get_block_dimensions\0"))
                .as_ptr(),
        );
    } else {};
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(block_height >= block_rows)
    {
        crate::platform::ferrisma_assert_fail(
            b"block_height >= block_rows\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8
                as *const core::ffi::c_char,
            1534 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 25],
                [core::ffi::c_char; 25],
            >(*b"av1_get_block_dimensions\0"))
                .as_ptr(),
        );
    } else {};
    let plane_block_width: core::ffi::c_int = block_width >> (*pd).subsampling_x;
    let plane_block_height: core::ffi::c_int = block_height >> (*pd).subsampling_y;
    let is_chroma_sub8_x: core::ffi::c_int = (plane > 0 as core::ffi::c_int
        && plane_block_width < 4 as core::ffi::c_int) as core::ffi::c_int;
    let is_chroma_sub8_y: core::ffi::c_int = (plane > 0 as core::ffi::c_int
        && plane_block_height < 4 as core::ffi::c_int) as core::ffi::c_int;
    if !width.is_null() {
        *width = plane_block_width + 2 as core::ffi::c_int * is_chroma_sub8_x;
        if cfg!(debug_assertions) as core::ffi::c_int != 0
            && !(*width >= 0 as core::ffi::c_int)
        {
            crate::platform::ferrisma_assert_fail(
                b"*width >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/blockd.h\0" as *const u8
                    as *const core::ffi::c_char,
                1542 as core::ffi::c_uint,
                (::core::mem::transmute::<
                    [u8; 25],
                    [core::ffi::c_char; 25],
                >(*b"av1_get_block_dimensions\0"))
                    .as_ptr(),
            );
        } else {};
    }
    if !height.is_null() {
        *height = plane_block_height + 2 as core::ffi::c_int * is_chroma_sub8_y;
        if cfg!(debug_assertions) as core::ffi::c_int != 0
            && !(*height >= 0 as core::ffi::c_int)
        {
            crate::platform::ferrisma_assert_fail(
                b"*height >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/blockd.h\0" as *const u8
                    as *const core::ffi::c_char,
                1546 as core::ffi::c_uint,
                (::core::mem::transmute::<
                    [u8; 25],
                    [core::ffi::c_char; 25],
                >(*b"av1_get_block_dimensions\0"))
                    .as_ptr(),
            );
        } else {};
    }
    if !rows_within_bounds.is_null() {
        *rows_within_bounds = (block_rows >> (*pd).subsampling_y)
            + 2 as core::ffi::c_int * is_chroma_sub8_y;
        if cfg!(debug_assertions) as core::ffi::c_int != 0
            && !(*rows_within_bounds >= 0 as core::ffi::c_int)
        {
            crate::platform::ferrisma_assert_fail(
                b"*rows_within_bounds >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/blockd.h\0" as *const u8
                    as *const core::ffi::c_char,
                1551 as core::ffi::c_uint,
                (::core::mem::transmute::<
                    [u8; 25],
                    [core::ffi::c_char; 25],
                >(*b"av1_get_block_dimensions\0"))
                    .as_ptr(),
            );
        } else {};
    }
    if !cols_within_bounds.is_null() {
        *cols_within_bounds = (block_cols >> (*pd).subsampling_x)
            + 2 as core::ffi::c_int * is_chroma_sub8_x;
        if cfg!(debug_assertions) as core::ffi::c_int != 0
            && !(*cols_within_bounds >= 0 as core::ffi::c_int)
        {
            crate::platform::ferrisma_assert_fail(
                b"*cols_within_bounds >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/blockd.h\0" as *const u8
                    as *const core::ffi::c_char,
                1556 as core::ffi::c_uint,
                (::core::mem::transmute::<
                    [u8; 25],
                    [core::ffi::c_char; 25],
                >(*b"av1_get_block_dimensions\0"))
                    .as_ptr(),
            );
        } else {};
    }
}
#[inline]
unsafe extern "C-unwind" fn frame_is_intra_only(cm: *const AV1_COMMON) -> core::ffi::c_int {
    return ((*cm).current_frame.frame_type as core::ffi::c_int
        == KEY_FRAME as core::ffi::c_int
        || (*cm).current_frame.frame_type as core::ffi::c_int
            == INTRA_ONLY_FRAME as core::ffi::c_int) as core::ffi::c_int;
}
#[inline]
unsafe extern "C-unwind" fn av1_get_skip_txfm_context(
    mut xd: *const MACROBLOCKD,
) -> core::ffi::c_int {
    let above_mi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let above_skip_txfm: core::ffi::c_int = if !above_mi.is_null() {
        (*above_mi).skip_txfm as core::ffi::c_int
    } else {
        0 as core::ffi::c_int
    };
    let left_skip_txfm: core::ffi::c_int = if !left_mi.is_null() {
        (*left_mi).skip_txfm as core::ffi::c_int
    } else {
        0 as core::ffi::c_int
    };
    return above_skip_txfm + left_skip_txfm;
}
#[inline]
unsafe extern "C-unwind" fn av1_get_palette_bsize_ctx(
    mut bsize: BLOCK_SIZE,
) -> core::ffi::c_int {
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !((bsize as core::ffi::c_int) < BLOCK_SIZES_ALL as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/pred_common.h\0" as *const u8
                as *const core::ffi::c_char,
            193 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 26],
                [core::ffi::c_char; 26],
            >(*b"av1_get_palette_bsize_ctx\0"))
                .as_ptr(),
        );
    } else {};
    return num_pels_log2_lookup[bsize as usize] as core::ffi::c_int
        - num_pels_log2_lookup[BLOCK_8X8 as core::ffi::c_int as usize]
            as core::ffi::c_int;
}
#[inline]
unsafe extern "C-unwind" fn av1_get_palette_mode_ctx(
    mut xd: *const MACROBLOCKD,
) -> core::ffi::c_int {
    let above_mi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let mut ctx: core::ffi::c_int = 0 as core::ffi::c_int;
    if !above_mi.is_null() {
        ctx
            += ((*above_mi)
                .palette_mode_info
                .palette_size[0 as core::ffi::c_int as usize] as core::ffi::c_int
                > 0 as core::ffi::c_int) as core::ffi::c_int;
    }
    if !left_mi.is_null() {
        ctx
            += ((*left_mi).palette_mode_info.palette_size[0 as core::ffi::c_int as usize]
                as core::ffi::c_int > 0 as core::ffi::c_int) as core::ffi::c_int;
    }
    return ctx;
}
#[inline]
unsafe extern "C-unwind" fn get_tx_size_context(
    mut xd: *const MACROBLOCKD,
) -> core::ffi::c_int {
    let mut mbmi: *const MB_MODE_INFO = *((*xd).mi)
        .offset(0 as core::ffi::c_int as isize);
    let above_mbmi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mbmi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let max_tx_size: TX_SIZE = max_txsize_rect_lookup[(*mbmi).bsize as usize];
    let max_tx_wide: core::ffi::c_int = tx_size_wide[max_tx_size as usize];
    let max_tx_high: core::ffi::c_int = tx_size_high[max_tx_size as usize];
    let has_above: core::ffi::c_int = (*xd).up_available as core::ffi::c_int;
    let has_left: core::ffi::c_int = (*xd).left_available as core::ffi::c_int;
    let mut above: core::ffi::c_int = (*((*xd).above_txfm_context)
        .offset(0 as core::ffi::c_int as isize) as core::ffi::c_int >= max_tx_wide)
        as core::ffi::c_int;
    let mut left: core::ffi::c_int = (*((*xd).left_txfm_context)
        .offset(0 as core::ffi::c_int as isize) as core::ffi::c_int >= max_tx_high)
        as core::ffi::c_int;
    if has_above != 0 {
        if is_inter_block(above_mbmi) != 0 {
            above = (block_size_wide[(*above_mbmi).bsize as usize] as core::ffi::c_int
                >= max_tx_wide) as core::ffi::c_int;
        }
    }
    if has_left != 0 {
        if is_inter_block(left_mbmi) != 0 {
            left = (block_size_high[(*left_mbmi).bsize as usize] as core::ffi::c_int
                >= max_tx_high) as core::ffi::c_int;
        }
    }
    if has_above != 0 && has_left != 0 {
        return above + left
    } else if has_above != 0 {
        return above
    } else if has_left != 0 {
        return left
    } else {
        return 0 as core::ffi::c_int
    };
}
#[inline]
unsafe extern "C-unwind" fn tx_size_to_depth(
    mut tx_size: TX_SIZE,
    mut bsize: BLOCK_SIZE,
) -> core::ffi::c_int {
    let mut ctx_size: TX_SIZE = max_txsize_rect_lookup[bsize as usize];
    let mut depth: core::ffi::c_int = 0 as core::ffi::c_int;
    while tx_size as core::ffi::c_int != ctx_size as core::ffi::c_int {
        depth += 1;
        ctx_size = sub_tx_size_map[ctx_size as usize];
        if cfg!(debug_assertions) as core::ffi::c_int != 0
            && !(depth <= 2 as core::ffi::c_int)
        {
            crate::platform::ferrisma_assert_fail(
                b"depth <= MAX_TX_DEPTH\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/block.h\0" as *const u8
                    as *const core::ffi::c_char,
                1527 as core::ffi::c_uint,
                (::core::mem::transmute::<
                    [u8; 17],
                    [core::ffi::c_char; 17],
                >(*b"tx_size_to_depth\0"))
                    .as_ptr(),
            );
        } else {};
    }
    return depth;
}
#[inline]
unsafe extern "C-unwind" fn av1_is_directional_mode(
    mut mode: PREDICTION_MODE,
) -> core::ffi::c_int {
    return (mode as core::ffi::c_int >= V_PRED as core::ffi::c_int
        && mode as core::ffi::c_int <= D67_PRED as core::ffi::c_int) as core::ffi::c_int;
}
#[inline]
unsafe extern "C-unwind" fn av1_use_angle_delta(mut bsize: BLOCK_SIZE) -> core::ffi::c_int {
    return (bsize as core::ffi::c_int >= BLOCK_8X8 as core::ffi::c_int)
        as core::ffi::c_int;
}
#[inline]
unsafe extern "C-unwind" fn av1_allow_intrabc(cm: *const AV1_COMMON) -> core::ffi::c_int {
    return (frame_is_intra_only(cm) != 0
        && (*cm).features.allow_screen_content_tools as core::ffi::c_int != 0
        && (*cm).features.allow_intrabc as core::ffi::c_int != 0) as core::ffi::c_int;
}
#[inline]
unsafe extern "C-unwind" fn av1_filter_intra_allowed_bsize(
    cm: *const AV1_COMMON,
    mut bs: BLOCK_SIZE,
) -> core::ffi::c_int {
    if (*(*cm).seq_params).enable_filter_intra == 0
        || bs as core::ffi::c_int == BLOCK_INVALID as core::ffi::c_int
    {
        return 0 as core::ffi::c_int;
    }
    return (block_size_wide[bs as usize] as core::ffi::c_int <= 32 as core::ffi::c_int
        && block_size_high[bs as usize] as core::ffi::c_int <= 32 as core::ffi::c_int)
        as core::ffi::c_int;
}
#[inline]
unsafe extern "C-unwind" fn av1_filter_intra_allowed(
    cm: *const AV1_COMMON,
    mut mbmi: *const MB_MODE_INFO,
) -> core::ffi::c_int {
    return ((*mbmi).mode as core::ffi::c_int == DC_PRED as core::ffi::c_int
        && (*mbmi).palette_mode_info.palette_size[0 as core::ffi::c_int as usize]
            as core::ffi::c_int == 0 as core::ffi::c_int
        && av1_filter_intra_allowed_bsize(cm, (*mbmi).bsize) != 0) as core::ffi::c_int;
}
pub const AV1_PROB_COST_SHIFT: core::ffi::c_int = 9 as core::ffi::c_int;
pub const RDDIV_BITS: core::ffi::c_int = 7 as core::ffi::c_int;
#[inline]
unsafe extern "C-unwind" fn lcg_next(mut state: *mut uint32_t) -> uint32_t {
    *state = (*state as core::ffi::c_ulonglong)
        .wrapping_mul(1103515245 as core::ffi::c_ulonglong)
        .wrapping_add(12345 as core::ffi::c_ulonglong) as uint32_t;
    return *state;
}
static mut av1_mode_defs: [MODE_DEFINITION; 169] = [
    {
        let mut init = MODE_DEFINITION {
            mode: NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: GLOBALMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: GLOBALMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: GLOBALMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: GLOBALMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: GLOBALMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: GLOBALMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: GLOBALMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAR_NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAR_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAR_NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAR_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAR_NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAR_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAR_NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAR_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAR_NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAR_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAR_NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAR_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAR_NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAR_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAR_NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAR_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAR_NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAR_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAR_NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAR_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAR_NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAR_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAR_NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAR_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAR_NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAR_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                LAST2_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAR_NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAR_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                LAST3_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAR_NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAR_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAR_NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEW_NEARMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: NEAR_NEWMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                ALTREF_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: DC_PRED as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: PAETH_PRED as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: SMOOTH_PRED as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: SMOOTH_V_PRED as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: SMOOTH_H_PRED as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: H_PRED as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: V_PRED as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: D135_PRED as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: D203_PRED as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: D157_PRED as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: D67_PRED as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: D113_PRED as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let mut init = MODE_DEFINITION {
            mode: D45_PRED as core::ffi::c_int as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
                NONE_FRAME as core::ffi::c_int as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
];
static mut winner_mode_count_allowed: [core::ffi::c_int; 3] = [
    1 as core::ffi::c_int,
    2 as core::ffi::c_int,
    3 as core::ffi::c_int,
];
#[inline]
unsafe extern "C-unwind" fn get_global_mv_mode_bias(
    mut cpi: *const AV1_COMP,
    mut mbmi: *const MB_MODE_INFO,
) -> core::ffi::c_float {
    if (*cpi).sf.inter_sf.bias_gm_mode_rd_scale_pct <= 0.0f32 {
        return 0.0f32;
    }
    if (*cpi).common.features.cur_frame_force_integer_mv {
        return 0.0f32;
    }
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !((*mbmi).mode as core::ffi::c_int == GLOBALMV as core::ffi::c_int
            || (*mbmi).mode as core::ffi::c_int == GLOBAL_GLOBALMV as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"mbmi->mode == GLOBALMV || mbmi->mode == GLOBAL_GLOBALMV\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt_utils.h\0" as *const u8
                as *const core::ffi::c_char,
            719 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 24],
                [core::ffi::c_char; 24],
            >(*b"get_global_mv_mode_bias\0"))
                .as_ptr(),
        );
    } else {};
    let mut ref_trans_type: TransformationType = (*cpi)
        .common
        .global_motion[(*mbmi).ref_frame[0 as core::ffi::c_int as usize] as usize]
        .wmtype;
    if is_global_mv_block(mbmi, ref_trans_type) != 0 {
        return (*cpi).sf.inter_sf.bias_gm_mode_rd_scale_pct / 100.0f32;
    }
    if has_second_ref(mbmi) != 0 {
        ref_trans_type = (*cpi)
            .common
            .global_motion[(*mbmi).ref_frame[1 as core::ffi::c_int as usize] as usize]
            .wmtype;
        if is_global_mv_block(mbmi, ref_trans_type) != 0 {
            return (*cpi).sf.inter_sf.bias_gm_mode_rd_scale_pct / 100.0f32;
        }
    }
    return 0.0f32;
}
#[inline]
unsafe extern "C-unwind" fn increase_motion_mode_rate(
    mut cpi: *const AV1_COMP,
    mut this_mbmi: *const MB_MODE_INFO,
    mut rate: core::ffi::c_int,
) -> core::ffi::c_int {
    let inter_sf: *const INTER_MODE_SPEED_FEATURES = &(*cpi).sf.inter_sf;
    let mut rd_bias_scale: core::ffi::c_double = 0.0f64;
    if (*this_mbmi).motion_mode as core::ffi::c_int == WARPED_CAUSAL as core::ffi::c_int
    {
        rd_bias_scale = (*inter_sf).bias_warp_mode_rd_scale_pct as core::ffi::c_double
            / 100.0f64;
    } else if (*this_mbmi).motion_mode as core::ffi::c_int
        == OBMC_CAUSAL as core::ffi::c_int
    {
        rd_bias_scale = (*inter_sf).bias_obmc_mode_rd_scale_pct as core::ffi::c_double
            / 100.0f64;
    } else if (*this_mbmi).mode as core::ffi::c_int == GLOBALMV as core::ffi::c_int
        || (*this_mbmi).mode as core::ffi::c_int == GLOBAL_GLOBALMV as core::ffi::c_int
    {
        rd_bias_scale = get_global_mv_mode_bias(cpi, this_mbmi) as core::ffi::c_double;
    }
    if rd_bias_scale <= 0.0f64 {
        return rate;
    }
    let mut scaled_rate: core::ffi::c_int = rate;
    scaled_rate
        += (rd_bias_scale * rate as core::ffi::c_double + 0.5f64) as core::ffi::c_int;
    return scaled_rate;
}
#[inline]
unsafe extern "C-unwind" fn store_winner_mode_stats(
    mut cpi: *const AV1_COMP,
    mut x: *mut MACROBLOCK,
    mut mbmi: *const MB_MODE_INFO,
    mut rd_cost: *mut RD_STATS,
    mut rd_cost_y: *mut RD_STATS,
    mut rd_cost_uv: *mut RD_STATS,
    mut mode_index: THR_MODES,
    mut color_map: *mut uint8_t,
    mut bsize: BLOCK_SIZE,
    mut this_rd: int64_t,
    mut multi_winner_mode_type: core::ffi::c_int,
    mut txfm_search_done: core::ffi::c_int,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let mut winner_mode_stats: *mut WinnerModeStats = (*x).winner_mode_stats;
    let mut mode_idx: core::ffi::c_int = 0 as core::ffi::c_int;
    let mut is_palette_mode: core::ffi::c_int = ((*mbmi)
        .palette_mode_info
        .palette_size[PLANE_TYPE_Y as core::ffi::c_int as usize] as core::ffi::c_int
        > 0 as core::ffi::c_int) as core::ffi::c_int;
    if multi_winner_mode_type == MULTI_WINNER_MODE_OFF as core::ffi::c_int {
        return;
    }
    if this_rd == INT64_MAX as int64_t {
        return;
    }
    if frame_is_intra_only(cm) == 0 && is_palette_mode != 0 {
        return;
    }
    let mut max_winner_mode_count: core::ffi::c_int = winner_mode_count_allowed[multi_winner_mode_type
        as usize];
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !((*x).winner_mode_count >= 0 as core::ffi::c_int
            && (*x).winner_mode_count <= max_winner_mode_count)
    {
        crate::platform::ferrisma_assert_fail(
            b"x->winner_mode_count >= 0 && x->winner_mode_count <= max_winner_mode_count\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt_utils.h\0" as *const u8
                as *const core::ffi::c_char,
            804 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 24],
                [core::ffi::c_char; 24],
            >(*b"store_winner_mode_stats\0"))
                .as_ptr(),
        );
    } else {};
    if (*x).winner_mode_count != 0 {
        mode_idx = 0 as core::ffi::c_int;
        while mode_idx < (*x).winner_mode_count {
            if (*winner_mode_stats.offset(mode_idx as isize)).rd > this_rd {
                break;
            }
            mode_idx += 1;
        }
        if mode_idx == max_winner_mode_count {
            return
        } else if mode_idx < max_winner_mode_count - 1 as core::ffi::c_int {
            memmove(
                &raw mut *winner_mode_stats
                    .offset((mode_idx + 1 as core::ffi::c_int) as isize)
                    as *mut WinnerModeStats as *mut core::ffi::c_void,
                &raw mut *winner_mode_stats.offset(mode_idx as isize) as *mut WinnerModeStats
                    as *const core::ffi::c_void,
                ((max_winner_mode_count - mode_idx - 1 as core::ffi::c_int) as size_t)
                    .wrapping_mul(::core::mem::size_of::<WinnerModeStats>() as size_t),
            );
        }
    }
    (*winner_mode_stats.offset(mode_idx as isize)).mbmi = *mbmi;
    (*winner_mode_stats.offset(mode_idx as isize)).rd = this_rd;
    (*winner_mode_stats.offset(mode_idx as isize)).mode_index = mode_index;
    if frame_is_intra_only(cm) == 0 && !rd_cost.is_null() && !rd_cost_y.is_null()
        && !rd_cost_uv.is_null()
    {
        let mut xd: *const MACROBLOCKD = &raw mut (*x).e_mbd;
        let skip_ctx: core::ffi::c_int = av1_get_skip_txfm_context(xd)
            as core::ffi::c_int;
        let is_intra_mode: core::ffi::c_int = ((av1_mode_defs[mode_index as usize].mode
            as core::ffi::c_int) < INTRA_MODE_END as core::ffi::c_int)
            as core::ffi::c_int;
        let skip_txfm: core::ffi::c_int = ((*mbmi).skip_txfm as core::ffi::c_int != 0
            && is_intra_mode == 0) as core::ffi::c_int;
        (*winner_mode_stats.offset(mode_idx as isize)).rd_cost = *rd_cost;
        if txfm_search_done != 0 {
            let skip_rate: core::ffi::c_int = (*x)
                .mode_costs
                .skip_txfm_cost[skip_ctx
                as usize][((*rd_cost).skip_txfm as core::ffi::c_int != 0
                || skip_txfm != 0) as core::ffi::c_int as usize];
            let scaled_skip_rate: core::ffi::c_int = increase_motion_mode_rate(
                cpi,
                mbmi,
                skip_rate,
            ) as core::ffi::c_int;
            (*winner_mode_stats.offset(mode_idx as isize)).rate_y = (*rd_cost_y).rate
                + scaled_skip_rate;
            (*winner_mode_stats.offset(mode_idx as isize)).rate_uv = (*rd_cost_uv).rate;
        }
    }
    if !color_map.is_null() {
        let xd_0: *const MACROBLOCKD = &raw mut (*x).e_mbd;
        let mut block_width: core::ffi::c_int = 0;
        let mut block_height: core::ffi::c_int = 0;
        av1_get_block_dimensions(
            bsize,
            AOM_PLANE_Y,
            xd_0,
            &raw mut block_width,
            &raw mut block_height,
            0 as *mut core::ffi::c_int,
            0 as *mut core::ffi::c_int,
        );
        memcpy(
            ((*winner_mode_stats.offset(mode_idx as isize)).color_index_map).as_mut_ptr()
                as *mut core::ffi::c_void,
            color_map as *const core::ffi::c_void,
            ((block_width * block_height) as size_t)
                .wrapping_mul(::core::mem::size_of::<uint8_t>() as size_t),
        );
    }
    (*x).winner_mode_count = if ((*x).winner_mode_count + 1 as core::ffi::c_int)
        < max_winner_mode_count
    {
        (*x).winner_mode_count + 1 as core::ffi::c_int
    } else {
        max_winner_mode_count
    };
}
#[inline]
unsafe extern "C-unwind" fn av1_calc_indices(
    mut data: *const int16_t,
    mut centroids: *const int16_t,
    mut indices: *mut uint8_t,
    mut n: core::ffi::c_int,
    mut k: core::ffi::c_int,
    mut dim: core::ffi::c_int,
) {
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(n > 0 as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"n > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.h\0" as *const u8
                as *const core::ffi::c_char,
            57 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 17],
                [core::ffi::c_char; 17],
            >(*b"av1_calc_indices\0"))
                .as_ptr(),
        );
    } else {};
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(k > 0 as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"k > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.h\0" as *const u8
                as *const core::ffi::c_char,
            58 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 17],
                [core::ffi::c_char; 17],
            >(*b"av1_calc_indices\0"))
                .as_ptr(),
        );
    } else {};
    if dim == 1 as core::ffi::c_int {
        av1_calc_indices_dim1_c(data, centroids, indices, 0 as *mut int64_t, n, k);
    } else if dim == 2 as core::ffi::c_int {
        av1_calc_indices_dim2_c(data, centroids, indices, 0 as *mut int64_t, n, k);
    } else {
        if cfg!(debug_assertions) as core::ffi::c_int != 0
            && !(0 as core::ffi::c_int != 0
                && !(b"Untemplated k means dimension\0" as *const u8
                    as *const core::ffi::c_char)
                    .is_null())
        {
            crate::platform::ferrisma_assert_fail(
                b"0 && \"Untemplated k means dimension\"\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/palette.h\0" as *const u8
                    as *const core::ffi::c_char,
                64 as core::ffi::c_uint,
                (::core::mem::transmute::<
                    [u8; 17],
                    [core::ffi::c_char; 17],
                >(*b"av1_calc_indices\0"))
                    .as_ptr(),
            );
        } else {};
    };
}
#[inline]
unsafe extern "C-unwind" fn av1_k_means(
    mut data: *const int16_t,
    mut centroids: *mut int16_t,
    mut indices: *mut uint8_t,
    mut n: core::ffi::c_int,
    mut k: core::ffi::c_int,
    mut dim: core::ffi::c_int,
    mut max_itr: core::ffi::c_int,
) {
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(n > 0 as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"n > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.h\0" as *const u8
                as *const core::ffi::c_char,
            91 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 12],
                [core::ffi::c_char; 12],
            >(*b"av1_k_means\0"))
                .as_ptr(),
        );
    } else {};
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(k > 0 as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"k > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.h\0" as *const u8
                as *const core::ffi::c_char,
            92 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 12],
                [core::ffi::c_char; 12],
            >(*b"av1_k_means\0"))
                .as_ptr(),
        );
    } else {};
    if dim == 1 as core::ffi::c_int {
        av1_k_means_dim1(data, centroids, indices, n, k, max_itr);
    } else if dim == 2 as core::ffi::c_int {
        av1_k_means_dim2(data, centroids, indices, n, k, max_itr);
    } else {
        if cfg!(debug_assertions) as core::ffi::c_int != 0
            && !(0 as core::ffi::c_int != 0
                && !(b"Untemplated k means dimension\0" as *const u8
                    as *const core::ffi::c_char)
                    .is_null())
        {
            crate::platform::ferrisma_assert_fail(
                b"0 && \"Untemplated k means dimension\"\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/palette.h\0" as *const u8
                    as *const core::ffi::c_char,
                98 as core::ffi::c_uint,
                (::core::mem::transmute::<
                    [u8; 12],
                    [core::ffi::c_char; 12],
                >(*b"av1_k_means\0"))
                    .as_ptr(),
            );
        } else {};
    };
}
pub const AV1_K_MEANS_DIM: core::ffi::c_int = 1 as core::ffi::c_int;
pub const AV1_K_MEANS_DIM_0: core::ffi::c_int = 2 as core::ffi::c_int;
unsafe extern "C-unwind" fn int16_comparer(
    mut a: *const core::ffi::c_void,
    mut b: *const core::ffi::c_void,
) -> core::ffi::c_int {
    return *(a as *mut int16_t) as core::ffi::c_int
        - *(b as *mut int16_t) as core::ffi::c_int;
}
unsafe extern "C-unwind" fn remove_duplicates(
    mut centroids: *mut int16_t,
    mut num_centroids: core::ffi::c_int,
) -> core::ffi::c_int {
    let mut num_unique: core::ffi::c_int = 0;
    let mut i: core::ffi::c_int = 0;
    qsort(
        centroids as *mut core::ffi::c_void,
        num_centroids as size_t,
        ::core::mem::size_of::<int16_t>() as size_t,
        Some(
            int16_comparer
                as unsafe extern "C-unwind" fn(
                    *const core::ffi::c_void,
                    *const core::ffi::c_void,
                ) -> core::ffi::c_int,
        ),
    );
    num_unique = 1 as core::ffi::c_int;
    i = 1 as core::ffi::c_int;
    while i < num_centroids {
        if *centroids.offset(i as isize) as core::ffi::c_int
            != *centroids.offset((i - 1 as core::ffi::c_int) as isize)
                as core::ffi::c_int
        {
            let fresh1 = num_unique;
            num_unique = num_unique + 1;
            *centroids.offset(fresh1 as isize) = *centroids.offset(i as isize);
        }
        i += 1;
    }
    return num_unique;
}
unsafe extern "C-unwind" fn delta_encode_cost(
    mut colors: *const core::ffi::c_int,
    mut num: core::ffi::c_int,
    mut bit_depth: core::ffi::c_int,
    mut min_val: core::ffi::c_int,
) -> core::ffi::c_int {
    if num <= 0 as core::ffi::c_int {
        return 0 as core::ffi::c_int;
    }
    let mut bits_cost: core::ffi::c_int = bit_depth;
    if num == 1 as core::ffi::c_int {
        return bits_cost;
    }
    bits_cost += 2 as core::ffi::c_int;
    let mut max_delta: core::ffi::c_int = 0 as core::ffi::c_int;
    let mut deltas: [core::ffi::c_int; 8] = [0; 8];
    let min_bits: core::ffi::c_int = bit_depth - 3 as core::ffi::c_int;
    let mut i: core::ffi::c_int = 1 as core::ffi::c_int;
    while i < num {
        let delta: core::ffi::c_int = *colors.offset(i as isize)
            - *colors.offset((i - 1 as core::ffi::c_int) as isize);
        deltas[(i - 1 as core::ffi::c_int) as usize] = delta;
        if cfg!(debug_assertions) as core::ffi::c_int != 0 && !(delta >= min_val) {
            crate::platform::ferrisma_assert_fail(
                b"delta >= min_val\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/palette.c\0" as *const u8
                    as *const core::ffi::c_char,
                77 as core::ffi::c_uint,
                (::core::mem::transmute::<
                    [u8; 18],
                    [core::ffi::c_char; 18],
                >(*b"delta_encode_cost\0"))
                    .as_ptr(),
            );
        } else {};
        if delta > max_delta {
            max_delta = delta;
        }
        i += 1;
    }
    let mut bits_per_delta: core::ffi::c_int = if aom_ceil_log2(
        max_delta + 1 as core::ffi::c_int - min_val,
    ) > min_bits
    {
        aom_ceil_log2(max_delta + 1 as core::ffi::c_int - min_val)
    } else {
        min_bits
    };
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(bits_per_delta <= bit_depth)
    {
        crate::platform::ferrisma_assert_fail(
            b"bits_per_delta <= bit_depth\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.c\0" as *const u8
                as *const core::ffi::c_char,
            81 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 18],
                [core::ffi::c_char; 18],
            >(*b"delta_encode_cost\0"))
                .as_ptr(),
        );
    } else {};
    let mut range: core::ffi::c_int = ((1 as core::ffi::c_int) << bit_depth)
        - *colors.offset(0 as core::ffi::c_int as isize) - min_val;
    let mut i_0: core::ffi::c_int = 0 as core::ffi::c_int;
    while i_0 < num - 1 as core::ffi::c_int {
        bits_cost += bits_per_delta;
        range -= deltas[i_0 as usize];
        bits_per_delta = if bits_per_delta < aom_ceil_log2(range) {
            bits_per_delta
        } else {
            aom_ceil_log2(range)
        };
        i_0 += 1;
    }
    return bits_cost;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_index_color_cache")]
pub unsafe extern "C-unwind" fn av1_index_color_cache(
    mut color_cache: *const uint16_t,
    mut n_cache: core::ffi::c_int,
    mut colors: *const uint16_t,
    mut n_colors: core::ffi::c_int,
    mut cache_color_found: *mut uint8_t,
    mut out_cache_colors: *mut core::ffi::c_int,
) -> core::ffi::c_int {
    if n_cache <= 0 as core::ffi::c_int {
        let mut i: core::ffi::c_int = 0 as core::ffi::c_int;
        while i < n_colors {
            *out_cache_colors.offset(i as isize) = *colors.offset(i as isize)
                as core::ffi::c_int;
            i += 1;
        }
        return n_colors;
    }
    memset(
        cache_color_found as *mut core::ffi::c_void,
        0 as core::ffi::c_int,
        (n_cache as size_t).wrapping_mul(::core::mem::size_of::<uint8_t>() as size_t),
    );
    let mut n_in_cache: core::ffi::c_int = 0 as core::ffi::c_int;
    let mut in_cache_flags: [core::ffi::c_int; 8] = [0; 8];
    memset(
        in_cache_flags.as_mut_ptr() as *mut core::ffi::c_void,
        0 as core::ffi::c_int,
        ::core::mem::size_of::<[core::ffi::c_int; 8]>() as size_t,
    );
    let mut i_0: core::ffi::c_int = 0 as core::ffi::c_int;
    while i_0 < n_cache && n_in_cache < n_colors {
        let mut j: core::ffi::c_int = 0 as core::ffi::c_int;
        while j < n_colors {
            if *colors.offset(j as isize) as core::ffi::c_int
                == *color_cache.offset(i_0 as isize) as core::ffi::c_int
            {
                in_cache_flags[j as usize] = 1 as core::ffi::c_int;
                *cache_color_found.offset(i_0 as isize) = 1 as uint8_t;
                n_in_cache += 1;
                break;
            } else {
                j += 1;
            }
        }
        i_0 += 1;
    }
    let mut j_0: core::ffi::c_int = 0 as core::ffi::c_int;
    let mut i_1: core::ffi::c_int = 0 as core::ffi::c_int;
    while i_1 < n_colors {
        if in_cache_flags[i_1 as usize] == 0 {
            let fresh0 = j_0;
            j_0 = j_0 + 1;
            *out_cache_colors.offset(fresh0 as isize) = *colors.offset(i_1 as isize)
                as core::ffi::c_int;
        }
        i_1 += 1;
    }
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(j_0 == n_colors - n_in_cache)
    {
        crate::platform::ferrisma_assert_fail(
            b"j == n_colors - n_in_cache\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.c\0" as *const u8
                as *const core::ffi::c_char,
            115 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 22],
                [core::ffi::c_char; 22],
            >(*b"av1_index_color_cache\0"))
                .as_ptr(),
        );
    } else {};
    return j_0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_get_palette_delta_bits_v")]
pub unsafe extern "C-unwind" fn av1_get_palette_delta_bits_v(
    pmi: *const PALETTE_MODE_INFO,
    mut bit_depth: core::ffi::c_int,
    mut zero_count: *mut core::ffi::c_int,
    mut min_bits: *mut core::ffi::c_int,
) -> core::ffi::c_int {
    let n: core::ffi::c_int = (*pmi).palette_size[1 as core::ffi::c_int as usize]
        as core::ffi::c_int;
    let max_val: core::ffi::c_int = (1 as core::ffi::c_int) << bit_depth;
    let mut max_d: core::ffi::c_int = 0 as core::ffi::c_int;
    *min_bits = bit_depth - 4 as core::ffi::c_int;
    *zero_count = 0 as core::ffi::c_int;
    let mut i: core::ffi::c_int = 1 as core::ffi::c_int;
    while i < n {
        let delta: core::ffi::c_int = (*pmi)
            .palette_colors[(2 as core::ffi::c_int * PALETTE_MAX_SIZE + i) as usize]
            as core::ffi::c_int
            - (*pmi)
                .palette_colors[(2 as core::ffi::c_int * PALETTE_MAX_SIZE + i
                - 1 as core::ffi::c_int) as usize] as core::ffi::c_int;
        let v: core::ffi::c_int = abs(delta) as core::ffi::c_int;
        let d: core::ffi::c_int = if v < max_val - v { v } else { max_val - v };
        if d > max_d {
            max_d = d;
        }
        if d == 0 as core::ffi::c_int {
            *zero_count += 1;
        }
        i += 1;
    }
    return if aom_ceil_log2(max_d + 1 as core::ffi::c_int) > *min_bits {
        aom_ceil_log2(max_d + 1 as core::ffi::c_int)
    } else {
        *min_bits
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_palette_color_cost_y")]
pub unsafe extern "C-unwind" fn av1_palette_color_cost_y(
    pmi: *const PALETTE_MODE_INFO,
    mut color_cache: *const uint16_t,
    mut n_cache: core::ffi::c_int,
    mut bit_depth: core::ffi::c_int,
) -> core::ffi::c_int {
    let n: core::ffi::c_int = (*pmi).palette_size[0 as core::ffi::c_int as usize]
        as core::ffi::c_int;
    let mut out_cache_colors: [core::ffi::c_int; 8] = [0; 8];
    let mut cache_color_found: [uint8_t; 16] = [0; 16];
    let n_out_cache: core::ffi::c_int = av1_index_color_cache(
        color_cache,
        n_cache,
        ((*pmi).palette_colors).as_ptr(),
        n,
        cache_color_found.as_mut_ptr(),
        out_cache_colors.as_mut_ptr(),
    ) as core::ffi::c_int;
    let total_bits: core::ffi::c_int = n_cache
        + delta_encode_cost(
            out_cache_colors.as_mut_ptr(),
            n_out_cache,
            bit_depth,
            1 as core::ffi::c_int,
        ) as core::ffi::c_int;
    return total_bits * ((1 as core::ffi::c_int) << AV1_PROB_COST_SHIFT);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_palette_color_cost_uv")]
pub unsafe extern "C-unwind" fn av1_palette_color_cost_uv(
    pmi: *const PALETTE_MODE_INFO,
    mut color_cache: *const uint16_t,
    mut n_cache: core::ffi::c_int,
    mut bit_depth: core::ffi::c_int,
) -> core::ffi::c_int {
    let n: core::ffi::c_int = (*pmi).palette_size[1 as core::ffi::c_int as usize]
        as core::ffi::c_int;
    let mut total_bits: core::ffi::c_int = 0 as core::ffi::c_int;
    let mut out_cache_colors: [core::ffi::c_int; 8] = [0; 8];
    let mut cache_color_found: [uint8_t; 16] = [0; 16];
    let n_out_cache: core::ffi::c_int = av1_index_color_cache(
        color_cache,
        n_cache,
        ((*pmi).palette_colors).as_ptr().offset(PALETTE_MAX_SIZE as isize),
        n,
        cache_color_found.as_mut_ptr(),
        out_cache_colors.as_mut_ptr(),
    ) as core::ffi::c_int;
    total_bits
        += n_cache
            + delta_encode_cost(
                out_cache_colors.as_mut_ptr(),
                n_out_cache,
                bit_depth,
                0 as core::ffi::c_int,
            );
    let mut zero_count: core::ffi::c_int = 0 as core::ffi::c_int;
    let mut min_bits_v: core::ffi::c_int = 0 as core::ffi::c_int;
    let bits_v: core::ffi::c_int = av1_get_palette_delta_bits_v(
        pmi,
        bit_depth,
        &raw mut zero_count,
        &raw mut min_bits_v,
    ) as core::ffi::c_int;
    let bits_using_delta: core::ffi::c_int = 2 as core::ffi::c_int + bit_depth
        + (bits_v + 1 as core::ffi::c_int) * (n - 1 as core::ffi::c_int) - zero_count;
    let bits_using_raw: core::ffi::c_int = bit_depth * n;
    total_bits
        += 1 as core::ffi::c_int
            + (if bits_using_delta < bits_using_raw {
                bits_using_delta
            } else {
                bits_using_raw
            });
    return total_bits * ((1 as core::ffi::c_int) << AV1_PROB_COST_SHIFT);
}
#[inline]
unsafe extern "C-unwind" fn extend_palette_color_map(
    color_map: *mut uint8_t,
    mut orig_width: core::ffi::c_int,
    mut orig_height: core::ffi::c_int,
    mut new_width: core::ffi::c_int,
    mut new_height: core::ffi::c_int,
) {
    let mut j: core::ffi::c_int = 0;
    if cfg!(debug_assertions) as core::ffi::c_int != 0 && !(new_width >= orig_width)
    {
        crate::platform::ferrisma_assert_fail(
            b"new_width >= orig_width\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.c\0" as *const u8
                as *const core::ffi::c_char,
            184 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 25],
                [core::ffi::c_char; 25],
            >(*b"extend_palette_color_map\0"))
                .as_ptr(),
        );
    } else {};
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(new_height >= orig_height)
    {
        crate::platform::ferrisma_assert_fail(
            b"new_height >= orig_height\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.c\0" as *const u8
                as *const core::ffi::c_char,
            185 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 25],
                [core::ffi::c_char; 25],
            >(*b"extend_palette_color_map\0"))
                .as_ptr(),
        );
    } else {};
    if new_width == orig_width && new_height == orig_height {
        return;
    }
    j = orig_height - 1 as core::ffi::c_int;
    while j >= 0 as core::ffi::c_int {
        memmove(
            color_map.offset((j * new_width) as isize) as *mut core::ffi::c_void,
            color_map.offset((j * orig_width) as isize) as *const core::ffi::c_void,
            orig_width as size_t,
        );
        memset(
            color_map.offset((j * new_width) as isize).offset(orig_width as isize)
                as *mut core::ffi::c_void,
            *color_map
                .offset((j * new_width + orig_width - 1 as core::ffi::c_int) as isize)
                as core::ffi::c_int,
            (new_width - orig_width) as size_t,
        );
        j -= 1;
    }
    j = orig_height;
    while j < new_height {
        memcpy(
            color_map.offset((j * new_width) as isize) as *mut core::ffi::c_void,
            color_map
                .offset(((orig_height - 1 as core::ffi::c_int) * new_width) as isize)
                as *const core::ffi::c_void,
            new_width as size_t,
        );
        j += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn optimize_palette_colors(
    mut color_cache: *mut uint16_t,
    mut n_cache: core::ffi::c_int,
    mut n_colors: core::ffi::c_int,
    mut stride: core::ffi::c_int,
    mut centroids: *mut int16_t,
    mut bit_depth: core::ffi::c_int,
) {
    if n_cache <= 0 as core::ffi::c_int {
        return;
    }
    let mut i: core::ffi::c_int = 0 as core::ffi::c_int;
    while i < n_colors * stride {
        let mut min_diff: core::ffi::c_int = abs(
            *centroids.offset(i as isize) as core::ffi::c_int
                - *color_cache.offset(0 as core::ffi::c_int as isize) as core::ffi::c_int,
        );
        let mut idx: core::ffi::c_int = 0 as core::ffi::c_int;
        let mut j: core::ffi::c_int = 1 as core::ffi::c_int;
        while j < n_cache {
            let this_diff: core::ffi::c_int = abs(
                *centroids.offset(i as isize) as core::ffi::c_int
                    - *color_cache.offset(j as isize) as core::ffi::c_int,
            ) as core::ffi::c_int;
            if this_diff < min_diff {
                min_diff = this_diff;
                idx = j;
            }
            j += 1;
        }
        let min_threshold: core::ffi::c_int = (4 as core::ffi::c_int)
            << bit_depth - 8 as core::ffi::c_int;
        if min_diff <= min_threshold {
            *centroids.offset(i as isize) = *color_cache.offset(idx as isize) as int16_t;
        }
        i += stride;
    }
}
#[inline]
unsafe extern "C-unwind" fn palette_rd_y(
    cpi: *const AV1_COMP,
    mut x: *mut MACROBLOCK,
    mut mbmi: *mut MB_MODE_INFO,
    mut bsize: BLOCK_SIZE,
    mut dc_mode_cost: core::ffi::c_int,
    mut data: *const int16_t,
    mut centroids: *mut int16_t,
    mut n: core::ffi::c_int,
    mut color_cache: *mut uint16_t,
    mut n_cache: core::ffi::c_int,
    mut do_header_rd_based_gating: bool,
    mut best_mbmi: *mut MB_MODE_INFO,
    mut best_palette_color_map: *mut uint8_t,
    mut best_rd: *mut int64_t,
    mut rate: *mut core::ffi::c_int,
    mut rate_tokenonly: *mut core::ffi::c_int,
    mut distortion: *mut int64_t,
    mut skippable: *mut uint8_t,
    mut beat_best_rd: *mut core::ffi::c_int,
    mut ctx: *mut PICK_MODE_CONTEXT,
    mut tx_type_map: *mut uint8_t,
    mut beat_best_palette_rd: *mut core::ffi::c_int,
    mut do_header_rd_based_breakout: *mut bool,
    mut discount_color_cost: core::ffi::c_int,
) {
    if !do_header_rd_based_breakout.is_null() {
        *do_header_rd_based_breakout = false_0 != 0;
    }
    optimize_palette_colors(
        color_cache,
        n_cache,
        n,
        1 as core::ffi::c_int,
        centroids,
        (*(*cpi).common.seq_params).bit_depth as core::ffi::c_int,
    );
    let num_unique_colors: core::ffi::c_int = remove_duplicates(centroids, n)
        as core::ffi::c_int;
    if num_unique_colors < PALETTE_MIN_SIZE {
        return;
    }
    let pmi: *mut PALETTE_MODE_INFO = &raw mut (*mbmi).palette_mode_info;
    if (*(*cpi).common.seq_params).use_highbitdepth != 0 {
        let mut i: core::ffi::c_int = 0 as core::ffi::c_int;
        while i < num_unique_colors {
            (*pmi).palette_colors[i as usize] = clip_pixel_highbd(
                *centroids.offset(i as isize) as core::ffi::c_int,
                (*(*cpi).common.seq_params).bit_depth as core::ffi::c_int,
            );
            i += 1;
        }
    } else {
        let mut i_0: core::ffi::c_int = 0 as core::ffi::c_int;
        while i_0 < num_unique_colors {
            (*pmi).palette_colors[i_0 as usize] = clip_pixel(
                *centroids.offset(i_0 as isize) as core::ffi::c_int,
            ) as uint16_t;
            i_0 += 1;
        }
    }
    (*pmi).palette_size[0 as core::ffi::c_int as usize] = num_unique_colors as uint8_t;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let color_map: *mut uint8_t = (*xd)
        .plane[0 as core::ffi::c_int as usize]
        .color_index_map;
    let mut block_width: core::ffi::c_int = 0;
    let mut block_height: core::ffi::c_int = 0;
    let mut rows: core::ffi::c_int = 0;
    let mut cols: core::ffi::c_int = 0;
    av1_get_block_dimensions(
        bsize,
        0 as core::ffi::c_int,
        xd,
        &raw mut block_width,
        &raw mut block_height,
        &raw mut rows,
        &raw mut cols,
    );
    av1_calc_indices(
        data,
        centroids,
        color_map,
        rows * cols,
        num_unique_colors,
        1 as core::ffi::c_int,
    );
    extend_palette_color_map(color_map, cols, rows, block_width, block_height);
    let mut tokenonly_rd_stats: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    let mut this_rate: core::ffi::c_int = 0;
    if do_header_rd_based_gating {
        if cfg!(debug_assertions) as core::ffi::c_int != 0
            && do_header_rd_based_breakout.is_null()
        {
            crate::platform::ferrisma_assert_fail(
                b"do_header_rd_based_breakout != NULL\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/palette.c\0" as *const u8
                    as *const core::ffi::c_char,
                272 as core::ffi::c_uint,
                (::core::mem::transmute::<
                    [u8; 13],
                    [core::ffi::c_char; 13],
                >(*b"palette_rd_y\0"))
                    .as_ptr(),
            );
        } else {};
        let palette_mode_rate: core::ffi::c_int = intra_mode_info_cost_y(
            cpi,
            x,
            mbmi,
            bsize,
            dc_mode_cost,
            discount_color_cost,
        ) as core::ffi::c_int;
        let header_rd: int64_t = (palette_mode_rate as int64_t * (*x).rdmult as int64_t
            + ((1 as core::ffi::c_int) << 9 as core::ffi::c_int >> 1 as core::ffi::c_int)
                as int64_t >> 9 as core::ffi::c_int)
            + (0 as core::ffi::c_int * ((1 as core::ffi::c_int) << RDDIV_BITS))
                as int64_t;
        let header_rd_shift: core::ffi::c_int = if (*cpi)
            .sf
            .intra_sf
            .prune_luma_palette_size_search_level == 1 as core::ffi::c_int
        {
            1 as core::ffi::c_int
        } else {
            0 as core::ffi::c_int
        };
        if header_rd >> header_rd_shift > *best_rd {
            *do_header_rd_based_breakout = true_0 != 0;
            return;
        }
        av1_pick_uniform_tx_size_type_yrd(
            cpi,
            x,
            &raw mut tokenonly_rd_stats,
            bsize,
            *best_rd,
        );
        if tokenonly_rd_stats.rate == INT_MAX {
            return;
        }
        this_rate = tokenonly_rd_stats.rate + palette_mode_rate;
    } else {
        av1_pick_uniform_tx_size_type_yrd(
            cpi,
            x,
            &raw mut tokenonly_rd_stats,
            bsize,
            *best_rd,
        );
        if tokenonly_rd_stats.rate == INT_MAX {
            return;
        }
        this_rate = tokenonly_rd_stats.rate
            + intra_mode_info_cost_y(
                cpi,
                x,
                mbmi,
                bsize,
                dc_mode_cost,
                discount_color_cost,
            );
    }
    let mut this_rd: int64_t = (this_rate as int64_t * (*x).rdmult as int64_t
        + ((1 as core::ffi::c_int) << 9 as core::ffi::c_int >> 1 as core::ffi::c_int)
            as int64_t >> 9 as core::ffi::c_int)
        + tokenonly_rd_stats.dist * ((1 as core::ffi::c_int) << RDDIV_BITS) as int64_t;
    if (*xd).lossless[(*mbmi).segment_id() as usize] == 0
        && block_signals_txsize((*mbmi).bsize) != 0
    {
        tokenonly_rd_stats.rate -= tx_size_cost(x, bsize, (*mbmi).tx_size);
    }
    let txfm_search_done: core::ffi::c_int = 1 as core::ffi::c_int;
    store_winner_mode_stats(
        cpi,
        x,
        mbmi,
        0 as *mut RD_STATS,
        0 as *mut RD_STATS,
        0 as *mut RD_STATS,
        THR_DC as core::ffi::c_int as THR_MODES,
        color_map,
        bsize,
        this_rd,
        (*cpi).sf.winner_mode_sf.multi_winner_mode_type as core::ffi::c_int,
        txfm_search_done,
    );
    if this_rd < *best_rd {
        *best_rd = this_rd;
        if !beat_best_rd.is_null() {
            *beat_best_rd = 1 as core::ffi::c_int;
        }
        memcpy(
            best_palette_color_map as *mut core::ffi::c_void,
            color_map as *const core::ffi::c_void,
            ((block_width * block_height) as size_t)
                .wrapping_mul(::core::mem::size_of::<uint8_t>() as size_t),
        );
        *best_mbmi = *mbmi;
        memcpy(
            tx_type_map as *mut core::ffi::c_void,
            (*xd).tx_type_map as *const core::ffi::c_void,
            ((*ctx).num_4x4_blk as size_t)
                .wrapping_mul(::core::mem::size_of::<uint8_t>() as size_t),
        );
        if !rate.is_null() {
            *rate = this_rate;
        }
        if !rate_tokenonly.is_null() {
            *rate_tokenonly = tokenonly_rd_stats.rate;
        }
        if !distortion.is_null() {
            *distortion = tokenonly_rd_stats.dist;
        }
        if !skippable.is_null() {
            *skippable = tokenonly_rd_stats.skip_txfm;
        }
        if !beat_best_palette_rd.is_null() {
            *beat_best_palette_rd = 1 as core::ffi::c_int;
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn is_iter_over(
    mut curr_idx: core::ffi::c_int,
    mut end_idx: core::ffi::c_int,
    mut step_size: core::ffi::c_int,
) -> core::ffi::c_int {
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(step_size != 0 as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"step_size != 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.c\0" as *const u8
                as *const core::ffi::c_char,
            327 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 13],
                [core::ffi::c_char; 13],
            >(*b"is_iter_over\0"))
                .as_ptr(),
        );
    } else {};
    return if step_size > 0 as core::ffi::c_int {
        (curr_idx >= end_idx) as core::ffi::c_int
    } else {
        (curr_idx <= end_idx) as core::ffi::c_int
    };
}
#[inline]
unsafe extern "C-unwind" fn perform_top_color_palette_search(
    cpi: *const AV1_COMP,
    mut x: *mut MACROBLOCK,
    mut mbmi: *mut MB_MODE_INFO,
    mut bsize: BLOCK_SIZE,
    mut dc_mode_cost: core::ffi::c_int,
    mut data: *const int16_t,
    mut top_colors: *mut int16_t,
    mut start_n: core::ffi::c_int,
    mut end_n: core::ffi::c_int,
    mut step_size: core::ffi::c_int,
    mut do_header_rd_based_gating: bool,
    mut last_n_searched: *mut core::ffi::c_int,
    mut color_cache: *mut uint16_t,
    mut n_cache: core::ffi::c_int,
    mut best_mbmi: *mut MB_MODE_INFO,
    mut best_palette_color_map: *mut uint8_t,
    mut best_rd: *mut int64_t,
    mut rate: *mut core::ffi::c_int,
    mut rate_tokenonly: *mut core::ffi::c_int,
    mut distortion: *mut int64_t,
    mut skippable: *mut uint8_t,
    mut beat_best_rd: *mut core::ffi::c_int,
    mut ctx: *mut PICK_MODE_CONTEXT,
    mut tx_type_map: *mut uint8_t,
    mut discount_color_cost: core::ffi::c_int,
) -> core::ffi::c_int {
    let mut centroids: [int16_t; 8] = [0; 8];
    let mut n: core::ffi::c_int = start_n;
    let mut top_color_winner: core::ffi::c_int = end_n;
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(!(step_size < 0 as core::ffi::c_int) || start_n > end_n)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(step_size < 0, start_n > end_n)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.c\0" as *const u8
                as *const core::ffi::c_char,
            348 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 33],
                [core::ffi::c_char; 33],
            >(*b"perform_top_color_palette_search\0"))
                .as_ptr(),
        );
    } else {};
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(!(step_size > 0 as core::ffi::c_int) || start_n < end_n)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(step_size > 0, start_n < end_n)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.c\0" as *const u8
                as *const core::ffi::c_char,
            350 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 33],
                [core::ffi::c_char; 33],
            >(*b"perform_top_color_palette_search\0"))
                .as_ptr(),
        );
    } else {};
    while is_iter_over(n, end_n, step_size) == 0 {
        let mut beat_best_palette_rd: core::ffi::c_int = 0 as core::ffi::c_int;
        let mut do_header_rd_based_breakout: bool = false_0 != 0;
        memcpy(
            centroids.as_mut_ptr() as *mut core::ffi::c_void,
            top_colors as *const core::ffi::c_void,
            (n as size_t).wrapping_mul(::core::mem::size_of::<int16_t>() as size_t),
        );
        palette_rd_y(
            cpi,
            x,
            mbmi,
            bsize,
            dc_mode_cost,
            data,
            centroids.as_mut_ptr(),
            n,
            color_cache,
            n_cache,
            do_header_rd_based_gating,
            best_mbmi,
            best_palette_color_map,
            best_rd,
            rate,
            rate_tokenonly,
            distortion,
            skippable,
            beat_best_rd,
            ctx,
            tx_type_map,
            &raw mut beat_best_palette_rd,
            &raw mut do_header_rd_based_breakout,
            discount_color_cost,
        );
        *last_n_searched = n;
        if do_header_rd_based_breakout {
            *last_n_searched = end_n;
            break;
        } else {
            if beat_best_palette_rd != 0 {
                top_color_winner = n;
            } else if (*cpi).sf.intra_sf.prune_palette_search_level
                == 2 as core::ffi::c_int
            {
                return top_color_winner
            }
            n += step_size;
        }
    }
    return top_color_winner;
}
#[inline]
unsafe extern "C-unwind" fn perform_k_means_palette_search(
    cpi: *const AV1_COMP,
    mut x: *mut MACROBLOCK,
    mut mbmi: *mut MB_MODE_INFO,
    mut bsize: BLOCK_SIZE,
    mut dc_mode_cost: core::ffi::c_int,
    mut data: *const int16_t,
    mut lower_bound: core::ffi::c_int,
    mut upper_bound: core::ffi::c_int,
    mut start_n: core::ffi::c_int,
    mut end_n: core::ffi::c_int,
    mut step_size: core::ffi::c_int,
    mut do_header_rd_based_gating: bool,
    mut last_n_searched: *mut core::ffi::c_int,
    mut color_cache: *mut uint16_t,
    mut n_cache: core::ffi::c_int,
    mut best_mbmi: *mut MB_MODE_INFO,
    mut best_palette_color_map: *mut uint8_t,
    mut best_rd: *mut int64_t,
    mut rate: *mut core::ffi::c_int,
    mut rate_tokenonly: *mut core::ffi::c_int,
    mut distortion: *mut int64_t,
    mut skippable: *mut uint8_t,
    mut beat_best_rd: *mut core::ffi::c_int,
    mut ctx: *mut PICK_MODE_CONTEXT,
    mut tx_type_map: *mut uint8_t,
    mut color_map: *mut uint8_t,
    mut data_points: core::ffi::c_int,
    mut discount_color_cost: core::ffi::c_int,
) -> core::ffi::c_int {
    let mut centroids: [int16_t; 8] = [0; 8];
    let max_itr: core::ffi::c_int = 50 as core::ffi::c_int;
    let mut n: core::ffi::c_int = start_n;
    let mut top_color_winner: core::ffi::c_int = end_n;
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(!(step_size < 0 as core::ffi::c_int) || start_n > end_n)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(step_size < 0, start_n > end_n)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.c\0" as *const u8
                as *const core::ffi::c_char,
            397 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 31],
                [core::ffi::c_char; 31],
            >(*b"perform_k_means_palette_search\0"))
                .as_ptr(),
        );
    } else {};
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(!(step_size > 0 as core::ffi::c_int) || start_n < end_n)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(step_size > 0, start_n < end_n)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.c\0" as *const u8
                as *const core::ffi::c_char,
            399 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 31],
                [core::ffi::c_char; 31],
            >(*b"perform_k_means_palette_search\0"))
                .as_ptr(),
        );
    } else {};
    while is_iter_over(n, end_n, step_size) == 0 {
        let mut beat_best_palette_rd: core::ffi::c_int = 0 as core::ffi::c_int;
        let mut do_header_rd_based_breakout: bool = false_0 != 0;
        let mut i: core::ffi::c_int = 0 as core::ffi::c_int;
        while i < n {
            centroids[i as usize] = (lower_bound
                + (2 as core::ffi::c_int * i + 1 as core::ffi::c_int)
                    * (upper_bound - lower_bound) / n / 2 as core::ffi::c_int)
                as int16_t;
            i += 1;
        }
        av1_k_means(
            data,
            centroids.as_mut_ptr(),
            color_map,
            data_points,
            n,
            1 as core::ffi::c_int,
            max_itr,
        );
        palette_rd_y(
            cpi,
            x,
            mbmi,
            bsize,
            dc_mode_cost,
            data,
            centroids.as_mut_ptr(),
            n,
            color_cache,
            n_cache,
            do_header_rd_based_gating,
            best_mbmi,
            best_palette_color_map,
            best_rd,
            rate,
            rate_tokenonly,
            distortion,
            skippable,
            beat_best_rd,
            ctx,
            tx_type_map,
            &raw mut beat_best_palette_rd,
            &raw mut do_header_rd_based_breakout,
            discount_color_cost,
        );
        *last_n_searched = n;
        if do_header_rd_based_breakout {
            *last_n_searched = end_n;
            break;
        } else {
            if beat_best_palette_rd != 0 {
                top_color_winner = n;
            } else if (*cpi).sf.intra_sf.prune_palette_search_level
                == 2 as core::ffi::c_int
            {
                return top_color_winner
            }
            n += step_size;
        }
    }
    return top_color_winner;
}
#[inline]
unsafe extern "C-unwind" fn set_stage2_params(
    mut min_n: *mut core::ffi::c_int,
    mut max_n: *mut core::ffi::c_int,
    mut step_size: *mut core::ffi::c_int,
    mut winner: core::ffi::c_int,
    mut end_n: core::ffi::c_int,
) {
    *min_n = if winner == PALETTE_MIN_SIZE {
        PALETTE_MIN_SIZE + 1 as core::ffi::c_int
    } else if winner - 1 as core::ffi::c_int > 2 as core::ffi::c_int {
        winner - 1 as core::ffi::c_int
    } else {
        2 as core::ffi::c_int
    };
    *max_n = if winner == end_n {
        winner - 1 as core::ffi::c_int
    } else if (winner + 1 as core::ffi::c_int) < 8 as core::ffi::c_int {
        winner + 1 as core::ffi::c_int
    } else {
        8 as core::ffi::c_int
    };
    *step_size = if 1 as core::ffi::c_int > *max_n - *min_n {
        1 as core::ffi::c_int
    } else {
        *max_n - *min_n
    };
}
#[inline]
unsafe extern "C-unwind" fn fill_data_and_get_bounds(
    mut src: *const uint8_t,
    src_stride: core::ffi::c_int,
    rows: core::ffi::c_int,
    cols: core::ffi::c_int,
    is_high_bitdepth: core::ffi::c_int,
    mut data: *mut int16_t,
    mut lower_bound: *mut core::ffi::c_int,
    mut upper_bound: *mut core::ffi::c_int,
) {
    if is_high_bitdepth != 0 {
        let mut src_ptr: *const uint16_t = ((src as uintptr_t) << 1 as core::ffi::c_int)
            as *mut uint16_t;
        *upper_bound = *src_ptr.offset(0 as core::ffi::c_int as isize)
            as core::ffi::c_int;
        *lower_bound = *upper_bound;
        let mut r: core::ffi::c_int = 0 as core::ffi::c_int;
        while r < rows {
            let mut c: core::ffi::c_int = 0 as core::ffi::c_int;
            while c < cols {
                let val: core::ffi::c_int = *src_ptr.offset(c as isize)
                    as core::ffi::c_int;
                *data.offset(c as isize) = val as int16_t;
                *lower_bound = if *lower_bound < val { *lower_bound } else { val };
                *upper_bound = if *upper_bound > val { *upper_bound } else { val };
                c += 1;
            }
            src_ptr = src_ptr.offset(src_stride as isize);
            data = data.offset(cols as isize);
            r += 1;
        }
        return;
    }
    *upper_bound = *src.offset(0 as core::ffi::c_int as isize) as core::ffi::c_int;
    *lower_bound = *upper_bound;
    let mut r_0: core::ffi::c_int = 0 as core::ffi::c_int;
    while r_0 < rows {
        let mut c_0: core::ffi::c_int = 0 as core::ffi::c_int;
        while c_0 < cols {
            let val_0: core::ffi::c_int = *src.offset(c_0 as isize) as core::ffi::c_int;
            *data.offset(c_0 as isize) = val_0 as int16_t;
            *lower_bound = if *lower_bound < val_0 { *lower_bound } else { val_0 };
            *upper_bound = if *upper_bound > val_0 { *upper_bound } else { val_0 };
            c_0 += 1;
        }
        src = src.offset(src_stride as isize);
        data = data.offset(cols as isize);
        r_0 += 1;
    }
}
unsafe extern "C-unwind" fn color_count_comp(
    mut c1: *const core::ffi::c_void,
    mut c2: *const core::ffi::c_void,
) -> core::ffi::c_int {
    let mut color_count1: *const ColorCount = c1 as *const ColorCount;
    let mut color_count2: *const ColorCount = c2 as *const ColorCount;
    if (*color_count1).count > (*color_count2).count {
        return -(1 as core::ffi::c_int);
    }
    if (*color_count1).count < (*color_count2).count {
        return 1 as core::ffi::c_int;
    }
    if (*color_count1).index < (*color_count2).index {
        return -(1 as core::ffi::c_int);
    }
    return 1 as core::ffi::c_int;
}
unsafe extern "C-unwind" fn find_top_colors(
    count_buf: *const core::ffi::c_int,
    mut bit_depth: core::ffi::c_int,
    mut n_colors: core::ffi::c_int,
    mut top_colors: *mut int16_t,
) {
    let mut top_color_counts: [ColorCount; 8] = [
        {
            let mut init = ColorCount {
                index: 0 as core::ffi::c_int,
                count: 0,
            };
            init
        },
        ColorCount { index: 0, count: 0 },
        ColorCount { index: 0, count: 0 },
        ColorCount { index: 0, count: 0 },
        ColorCount { index: 0, count: 0 },
        ColorCount { index: 0, count: 0 },
        ColorCount { index: 0, count: 0 },
        ColorCount { index: 0, count: 0 },
    ];
    let mut n_color_count: core::ffi::c_int = 0 as core::ffi::c_int;
    let mut i: core::ffi::c_int = 0 as core::ffi::c_int;
    while i < (1 as core::ffi::c_int) << bit_depth {
        if *count_buf.offset(i as isize) > 0 as core::ffi::c_int {
            if n_color_count < n_colors {
                top_color_counts[n_color_count as usize].index = i;
                top_color_counts[n_color_count as usize].count = *count_buf
                    .offset(i as isize);
                n_color_count += 1;
                if n_color_count == n_colors {
                    qsort(
                        top_color_counts.as_mut_ptr() as *mut core::ffi::c_void,
                        n_colors as size_t,
                        ::core::mem::size_of::<ColorCount>() as size_t,
                        Some(
                            color_count_comp
                                as unsafe extern "C-unwind" fn(
                                    *const core::ffi::c_void,
                                    *const core::ffi::c_void,
                                ) -> core::ffi::c_int,
                        ),
                    );
                }
            } else if *count_buf.offset(i as isize)
                > top_color_counts[(n_colors - 1 as core::ffi::c_int) as usize].count
            {
                let mut j: core::ffi::c_int = n_colors - 1 as core::ffi::c_int;
                while j >= 1 as core::ffi::c_int
                    && *count_buf.offset(i as isize)
                        > top_color_counts[(j - 1 as core::ffi::c_int) as usize].count
                {
                    j -= 1;
                }
                memmove(
                    top_color_counts
                        .as_mut_ptr()
                        .offset(j as isize)
                        .offset(1 as core::ffi::c_int as isize)
                        as *mut core::ffi::c_void,
                    top_color_counts.as_mut_ptr().offset(j as isize)
                        as *const core::ffi::c_void,
                    ((n_colors - j - 1 as core::ffi::c_int) as size_t)
                        .wrapping_mul(::core::mem::size_of::<ColorCount>() as size_t),
                );
                top_color_counts[j as usize].index = i;
                top_color_counts[j as usize].count = *count_buf.offset(i as isize);
            }
        }
        i += 1;
    }
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(n_color_count == n_colors)
    {
        crate::platform::ferrisma_assert_fail(
            b"n_color_count == n_colors\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.c\0" as *const u8
                as *const core::ffi::c_char,
            533 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 16],
                [core::ffi::c_char; 16],
            >(*b"find_top_colors\0"))
                .as_ptr(),
        );
    } else {};
    let mut i_0: core::ffi::c_int = 0 as core::ffi::c_int;
    while i_0 < n_colors {
        *top_colors.offset(i_0 as isize) = top_color_counts[i_0 as usize].index
            as int16_t;
        i_0 += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_rd_pick_palette_intra_sby")]
pub unsafe extern "C-unwind" fn av1_rd_pick_palette_intra_sby(
    mut cpi: *const AV1_COMP,
    mut x: *mut MACROBLOCK,
    mut bsize: BLOCK_SIZE,
    mut dc_mode_cost: core::ffi::c_int,
    mut best_mbmi: *mut MB_MODE_INFO,
    mut best_palette_color_map: *mut uint8_t,
    mut best_rd: *mut int64_t,
    mut rate: *mut core::ffi::c_int,
    mut rate_tokenonly: *mut core::ffi::c_int,
    mut distortion: *mut int64_t,
    mut skippable: *mut uint8_t,
    mut beat_best_rd: *mut core::ffi::c_int,
    mut ctx: *mut PICK_MODE_CONTEXT,
    mut tx_type_map: *mut uint8_t,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0 as core::ffi::c_int as isize);
    if cfg!(debug_assertions) as core::ffi::c_int != 0 && is_inter_block(mbmi) != 0
    {
        crate::platform::ferrisma_assert_fail(
            b"!is_inter_block(mbmi)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.c\0" as *const u8
                as *const core::ffi::c_char,
            547 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 30],
                [core::ffi::c_char; 30],
            >(*b"av1_rd_pick_palette_intra_sby\0"))
                .as_ptr(),
        );
    } else {};
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && av1_allow_palette(
            (*cpi).common.features.allow_screen_content_tools as core::ffi::c_int,
            bsize,
        ) == 0
    {
        crate::platform::ferrisma_assert_fail(
            b"av1_allow_palette(cpi->common.features.allow_screen_content_tools, bsize)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.c\0" as *const u8
                as *const core::ffi::c_char,
            549 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 30],
                [core::ffi::c_char; 30],
            >(*b"av1_rd_pick_palette_intra_sby\0"))
                .as_ptr(),
        );
    } else {};
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(8 as core::ffi::c_int == 8 as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"PALETTE_MAX_SIZE == 8\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.c\0" as *const u8
                as *const core::ffi::c_char,
            550 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 30],
                [core::ffi::c_char; 30],
            >(*b"av1_rd_pick_palette_intra_sby\0"))
                .as_ptr(),
        );
    } else {};
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(2 as core::ffi::c_int == 2 as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"PALETTE_MIN_SIZE == 2\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.c\0" as *const u8
                as *const core::ffi::c_char,
            551 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 30],
                [core::ffi::c_char; 30],
            >(*b"av1_rd_pick_palette_intra_sby\0"))
                .as_ptr(),
        );
    } else {};
    let src_stride: core::ffi::c_int = (*x)
        .plane[0 as core::ffi::c_int as usize]
        .src
        .stride;
    let src: *const uint8_t = (*x).plane[0 as core::ffi::c_int as usize].src.buf;
    let mut block_width: core::ffi::c_int = 0;
    let mut block_height: core::ffi::c_int = 0;
    let mut rows: core::ffi::c_int = 0;
    let mut cols: core::ffi::c_int = 0;
    av1_get_block_dimensions(
        bsize,
        0 as core::ffi::c_int,
        xd,
        &raw mut block_width,
        &raw mut block_height,
        &raw mut rows,
        &raw mut cols,
    );
    let seq_params: *const SequenceHeader = (*cpi).common.seq_params;
    let is_hbd: core::ffi::c_int = (*seq_params).use_highbitdepth as core::ffi::c_int;
    let bit_depth: core::ffi::c_int = (*seq_params).bit_depth as core::ffi::c_int;
    let discount_color_cost: core::ffi::c_int = (*cpi).sf.rt_sf.discount_color_cost;
    let mut unused: core::ffi::c_int = 0;
    let mut count_buf = core::mem::MaybeUninit::<[core::ffi::c_int; 4096]>::uninit();
    let mut colors: core::ffi::c_int = 0;
    let mut colors_threshold: core::ffi::c_int = 0 as core::ffi::c_int;
    if is_hbd != 0 {
        let mut count_buf_8bit = core::mem::MaybeUninit::<[core::ffi::c_int; 256]>::uninit();
        av1_count_colors_highbd(
            src,
            src_stride,
            rows,
            cols,
            bit_depth,
            count_buf.as_mut_ptr() as *mut core::ffi::c_int,
            count_buf_8bit.as_mut_ptr() as *mut core::ffi::c_int,
            &raw mut colors_threshold,
            &raw mut colors,
        );
    } else {
        av1_count_colors(
            src,
            src_stride,
            rows,
            cols,
            count_buf.as_mut_ptr() as *mut core::ffi::c_int,
            &raw mut colors,
        );
        colors_threshold = colors;
    }
    let color_map: *mut uint8_t = (*xd)
        .plane[0 as core::ffi::c_int as usize]
        .color_index_map;
    let mut color_thresh_palette: core::ffi::c_int = (*x).color_palette_thresh;
    if (*cpi).sf.rt_sf.use_nonrd_pick_mode != 0
        && (*cpi).sf.rt_sf.increase_color_thresh_palette as core::ffi::c_int != 0
        && (*cpi).rc.high_source_sad != 0
        && (*x).source_variance > 50 as core::ffi::c_uint
    {
        let mut norm_color_dist: int64_t = 0 as int64_t;
        if (*x).color_sensitivity[0 as core::ffi::c_int as usize] as core::ffi::c_int
            != 0
            || (*x).color_sensitivity[1 as core::ffi::c_int as usize] as core::ffi::c_int
                != 0
        {
            norm_color_dist = (*x).min_dist_inter_uv
                >> mi_size_wide_log2[bsize as usize] as core::ffi::c_int
                    + mi_size_high_log2[bsize as usize] as core::ffi::c_int;
            if (*x).color_sensitivity[0 as core::ffi::c_int as usize] as core::ffi::c_int
                != 0
                && (*x).color_sensitivity[1 as core::ffi::c_int as usize]
                    as core::ffi::c_int != 0
            {
                norm_color_dist = norm_color_dist >> 1 as core::ffi::c_int;
            }
        }
        if norm_color_dist < 8000 as int64_t {
            color_thresh_palette += 20 as core::ffi::c_int;
        }
    }
    if colors_threshold > 1 as core::ffi::c_int
        && colors_threshold <= color_thresh_palette
    {
        let data: *mut int16_t = ((*(*x).palette_buffer).kmeans_data_buf).as_mut_ptr();
        let mut centroids: [int16_t; 8] = [0; 8];
        let mut lower_bound: core::ffi::c_int = 0;
        let mut upper_bound: core::ffi::c_int = 0;
        fill_data_and_get_bounds(
            src,
            src_stride,
            rows,
            cols,
            is_hbd,
            data,
            &raw mut lower_bound,
            &raw mut upper_bound,
        );
        (*mbmi).mode = DC_PRED as core::ffi::c_int as PREDICTION_MODE;
        (*mbmi).filter_intra_mode_info.use_filter_intra = 0 as uint8_t;
        let mut color_cache: [uint16_t; 16] = [0; 16];
        let n_cache: core::ffi::c_int = av1_get_palette_cache(
            xd,
            0 as core::ffi::c_int,
            color_cache.as_mut_ptr(),
        ) as core::ffi::c_int;
        let mut top_colors: [int16_t; 8] = [
            0 as core::ffi::c_int as int16_t,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
        ];
        find_top_colors(
            count_buf.as_ptr() as *const core::ffi::c_int,
            bit_depth,
            if colors < 8 as core::ffi::c_int { colors } else { 8 as core::ffi::c_int },
            top_colors.as_mut_ptr(),
        );
        let do_header_rd_based_gating: bool = (*cpi)
            .sf
            .intra_sf
            .prune_luma_palette_size_search_level != 0 as core::ffi::c_int;
        if (*cpi).sf.intra_sf.prune_palette_search_level == 1 as core::ffi::c_int
            && colors > PALETTE_MIN_SIZE
        {
            let start_n_lookup_table: [uint8_t; 9] = [
                0 as core::ffi::c_int as uint8_t,
                0 as core::ffi::c_int as uint8_t,
                0 as core::ffi::c_int as uint8_t,
                3 as core::ffi::c_int as uint8_t,
                3 as core::ffi::c_int as uint8_t,
                2 as core::ffi::c_int as uint8_t,
                3 as core::ffi::c_int as uint8_t,
                3 as core::ffi::c_int as uint8_t,
                2 as core::ffi::c_int as uint8_t,
            ];
            let step_size_lookup_table: [uint8_t; 9] = [
                0 as core::ffi::c_int as uint8_t,
                0 as core::ffi::c_int as uint8_t,
                0 as core::ffi::c_int as uint8_t,
                3 as core::ffi::c_int as uint8_t,
                3 as core::ffi::c_int as uint8_t,
                3 as core::ffi::c_int as uint8_t,
                3 as core::ffi::c_int as uint8_t,
                3 as core::ffi::c_int as uint8_t,
                3 as core::ffi::c_int as uint8_t,
            ];
            let max_n: core::ffi::c_int = if colors < 8 as core::ffi::c_int {
                colors
            } else {
                8 as core::ffi::c_int
            };
            let min_n: core::ffi::c_int = start_n_lookup_table[max_n as usize]
                as core::ffi::c_int;
            let step_size: core::ffi::c_int = step_size_lookup_table[max_n as usize]
                as core::ffi::c_int;
            if cfg!(debug_assertions) as core::ffi::c_int != 0
                && !(min_n >= 2 as core::ffi::c_int)
            {
                crate::platform::ferrisma_assert_fail(
                    b"min_n >= PALETTE_MIN_SIZE\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/palette.c\0" as *const u8
                        as *const core::ffi::c_char,
                    656 as core::ffi::c_uint,
                    (::core::mem::transmute::<
                        [u8; 30],
                        [core::ffi::c_char; 30],
                    >(*b"av1_rd_pick_palette_intra_sby\0"))
                        .as_ptr(),
                );
            } else {};
            let top_color_winner: core::ffi::c_int = perform_top_color_palette_search(
                cpi,
                x,
                mbmi,
                bsize,
                dc_mode_cost,
                data,
                top_colors.as_mut_ptr(),
                min_n,
                max_n + 1 as core::ffi::c_int,
                step_size,
                do_header_rd_based_gating,
                &raw mut unused,
                color_cache.as_mut_ptr(),
                n_cache,
                best_mbmi,
                best_palette_color_map,
                best_rd,
                rate,
                rate_tokenonly,
                distortion,
                skippable,
                beat_best_rd,
                ctx,
                tx_type_map,
                discount_color_cost,
            ) as core::ffi::c_int;
            if top_color_winner <= max_n {
                let mut stage2_min_n: core::ffi::c_int = 0;
                let mut stage2_max_n: core::ffi::c_int = 0;
                let mut stage2_step_size: core::ffi::c_int = 0;
                set_stage2_params(
                    &raw mut stage2_min_n,
                    &raw mut stage2_max_n,
                    &raw mut stage2_step_size,
                    top_color_winner,
                    max_n,
                );
                perform_top_color_palette_search(
                    cpi,
                    x,
                    mbmi,
                    bsize,
                    dc_mode_cost,
                    data,
                    top_colors.as_mut_ptr(),
                    stage2_min_n,
                    stage2_max_n + 1 as core::ffi::c_int,
                    stage2_step_size,
                    false_0 != 0,
                    &raw mut unused,
                    color_cache.as_mut_ptr(),
                    n_cache,
                    best_mbmi,
                    best_palette_color_map,
                    best_rd,
                    rate,
                    rate_tokenonly,
                    distortion,
                    skippable,
                    beat_best_rd,
                    ctx,
                    tx_type_map,
                    discount_color_cost,
                );
            }
            let k_means_winner: core::ffi::c_int = perform_k_means_palette_search(
                cpi,
                x,
                mbmi,
                bsize,
                dc_mode_cost,
                data,
                lower_bound,
                upper_bound,
                min_n,
                max_n + 1 as core::ffi::c_int,
                step_size,
                do_header_rd_based_gating,
                &raw mut unused,
                color_cache.as_mut_ptr(),
                n_cache,
                best_mbmi,
                best_palette_color_map,
                best_rd,
                rate,
                rate_tokenonly,
                distortion,
                skippable,
                beat_best_rd,
                ctx,
                tx_type_map,
                color_map,
                rows * cols,
                discount_color_cost,
            ) as core::ffi::c_int;
            if k_means_winner <= max_n {
                let mut start_n_stage2: core::ffi::c_int = 0;
                let mut end_n_stage2: core::ffi::c_int = 0;
                let mut step_size_stage2: core::ffi::c_int = 0;
                set_stage2_params(
                    &raw mut start_n_stage2,
                    &raw mut end_n_stage2,
                    &raw mut step_size_stage2,
                    k_means_winner,
                    max_n,
                );
                perform_k_means_palette_search(
                    cpi,
                    x,
                    mbmi,
                    bsize,
                    dc_mode_cost,
                    data,
                    lower_bound,
                    upper_bound,
                    start_n_stage2,
                    end_n_stage2 + 1 as core::ffi::c_int,
                    step_size_stage2,
                    false_0 != 0,
                    &raw mut unused,
                    color_cache.as_mut_ptr(),
                    n_cache,
                    best_mbmi,
                    best_palette_color_map,
                    best_rd,
                    rate,
                    rate_tokenonly,
                    distortion,
                    skippable,
                    beat_best_rd,
                    ctx,
                    tx_type_map,
                    color_map,
                    rows * cols,
                    discount_color_cost,
                );
            }
        } else {
            let max_n_0: core::ffi::c_int = if colors < 8 as core::ffi::c_int {
                colors
            } else {
                8 as core::ffi::c_int
            };
            let min_n_0: core::ffi::c_int = PALETTE_MIN_SIZE;
            let mut last_n_searched: core::ffi::c_int = min_n_0;
            perform_top_color_palette_search(
                cpi,
                x,
                mbmi,
                bsize,
                dc_mode_cost,
                data,
                top_colors.as_mut_ptr(),
                min_n_0,
                max_n_0 + 1 as core::ffi::c_int,
                1 as core::ffi::c_int,
                do_header_rd_based_gating,
                &raw mut last_n_searched,
                color_cache.as_mut_ptr(),
                n_cache,
                best_mbmi,
                best_palette_color_map,
                best_rd,
                rate,
                rate_tokenonly,
                distortion,
                skippable,
                beat_best_rd,
                ctx,
                tx_type_map,
                discount_color_cost,
            );
            if last_n_searched < max_n_0 {
                perform_top_color_palette_search(
                    cpi,
                    x,
                    mbmi,
                    bsize,
                    dc_mode_cost,
                    data,
                    top_colors.as_mut_ptr(),
                    max_n_0,
                    last_n_searched,
                    -(1 as core::ffi::c_int),
                    false_0 != 0,
                    &raw mut unused,
                    color_cache.as_mut_ptr(),
                    n_cache,
                    best_mbmi,
                    best_palette_color_map,
                    best_rd,
                    rate,
                    rate_tokenonly,
                    distortion,
                    skippable,
                    beat_best_rd,
                    ctx,
                    tx_type_map,
                    discount_color_cost,
                );
            }
            if colors == PALETTE_MIN_SIZE {
                if cfg!(debug_assertions) as core::ffi::c_int != 0
                    && !(colors == 2 as core::ffi::c_int)
                {
                    crate::platform::ferrisma_assert_fail(
                        b"colors == 2\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/palette.c\0" as *const u8
                            as *const core::ffi::c_char,
                        725 as core::ffi::c_uint,
                        (::core::mem::transmute::<
                            [u8; 30],
                            [core::ffi::c_char; 30],
                        >(*b"av1_rd_pick_palette_intra_sby\0"))
                            .as_ptr(),
                    );
                } else {};
                centroids[0 as core::ffi::c_int as usize] = lower_bound as int16_t;
                centroids[1 as core::ffi::c_int as usize] = upper_bound as int16_t;
                palette_rd_y(
                    cpi,
                    x,
                    mbmi,
                    bsize,
                    dc_mode_cost,
                    data,
                    centroids.as_mut_ptr(),
                    colors,
                    color_cache.as_mut_ptr(),
                    n_cache,
                    false_0 != 0,
                    best_mbmi,
                    best_palette_color_map,
                    best_rd,
                    rate,
                    rate_tokenonly,
                    distortion,
                    skippable,
                    beat_best_rd,
                    ctx,
                    tx_type_map,
                    0 as *mut core::ffi::c_int,
                    0 as *mut bool,
                    discount_color_cost,
                );
            } else {
                last_n_searched = min_n_0;
                perform_k_means_palette_search(
                    cpi,
                    x,
                    mbmi,
                    bsize,
                    dc_mode_cost,
                    data,
                    lower_bound,
                    upper_bound,
                    min_n_0,
                    max_n_0 + 1 as core::ffi::c_int,
                    1 as core::ffi::c_int,
                    do_header_rd_based_gating,
                    &raw mut last_n_searched,
                    color_cache.as_mut_ptr(),
                    n_cache,
                    best_mbmi,
                    best_palette_color_map,
                    best_rd,
                    rate,
                    rate_tokenonly,
                    distortion,
                    skippable,
                    beat_best_rd,
                    ctx,
                    tx_type_map,
                    color_map,
                    rows * cols,
                    discount_color_cost,
                );
                if last_n_searched < max_n_0 {
                    perform_k_means_palette_search(
                        cpi,
                        x,
                        mbmi,
                        bsize,
                        dc_mode_cost,
                        data,
                        lower_bound,
                        upper_bound,
                        max_n_0,
                        last_n_searched,
                        -(1 as core::ffi::c_int),
                        false_0 != 0,
                        &raw mut unused,
                        color_cache.as_mut_ptr(),
                        n_cache,
                        best_mbmi,
                        best_palette_color_map,
                        best_rd,
                        rate,
                        rate_tokenonly,
                        distortion,
                        skippable,
                        beat_best_rd,
                        ctx,
                        tx_type_map,
                        color_map,
                        rows * cols,
                        discount_color_cost,
                    );
                }
            }
        }
    }
    if (*best_mbmi).palette_mode_info.palette_size[0 as core::ffi::c_int as usize]
        as core::ffi::c_int > 0 as core::ffi::c_int
    {
        memcpy(
            color_map as *mut core::ffi::c_void,
            best_palette_color_map as *const core::ffi::c_void,
            ((block_width * block_height) as size_t)
                .wrapping_mul(::core::mem::size_of::<uint8_t>() as size_t),
        );
    }
    *mbmi = *best_mbmi;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_rd_pick_palette_intra_sbuv")]
pub unsafe extern "C-unwind" fn av1_rd_pick_palette_intra_sbuv(
    mut cpi: *const AV1_COMP,
    mut x: *mut MACROBLOCK,
    mut dc_mode_cost: core::ffi::c_int,
    mut best_palette_color_map: *mut uint8_t,
    best_mbmi: *mut MB_MODE_INFO,
    mut best_rd: *mut int64_t,
    mut rate: *mut core::ffi::c_int,
    mut rate_tokenonly: *mut core::ffi::c_int,
    mut distortion: *mut int64_t,
    mut skippable: *mut uint8_t,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0 as core::ffi::c_int as isize);
    if cfg!(debug_assertions) as core::ffi::c_int != 0 && is_inter_block(mbmi) != 0
    {
        crate::platform::ferrisma_assert_fail(
            b"!is_inter_block(mbmi)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.c\0" as *const u8
                as *const core::ffi::c_char,
            772 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 31],
                [core::ffi::c_char; 31],
            >(*b"av1_rd_pick_palette_intra_sbuv\0"))
                .as_ptr(),
        );
    } else {};
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && av1_allow_palette(
            (*cpi).common.features.allow_screen_content_tools as core::ffi::c_int,
            (*mbmi).bsize,
        ) == 0
    {
        crate::platform::ferrisma_assert_fail(
            b"av1_allow_palette(cpi->common.features.allow_screen_content_tools, mbmi->bsize)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.c\0" as *const u8
                as *const core::ffi::c_char,
            774 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 31],
                [core::ffi::c_char; 31],
            >(*b"av1_rd_pick_palette_intra_sbuv\0"))
                .as_ptr(),
        );
    } else {};
    let pmi: *mut PALETTE_MODE_INFO = &raw mut (*mbmi).palette_mode_info;
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    let seq_params: *const SequenceHeader = (*cpi).common.seq_params;
    let mut this_rate: core::ffi::c_int = 0;
    let mut this_rd: int64_t = 0;
    let mut colors_u: core::ffi::c_int = 0;
    let mut colors_v: core::ffi::c_int = 0;
    let mut colors_threshold_u: core::ffi::c_int = 0 as core::ffi::c_int;
    let mut colors_threshold_v: core::ffi::c_int = 0 as core::ffi::c_int;
    let mut colors_threshold: core::ffi::c_int = 0 as core::ffi::c_int;
    let src_stride: core::ffi::c_int = (*x)
        .plane[1 as core::ffi::c_int as usize]
        .src
        .stride;
    let src_u: *const uint8_t = (*x).plane[1 as core::ffi::c_int as usize].src.buf;
    let src_v: *const uint8_t = (*x).plane[2 as core::ffi::c_int as usize].src.buf;
    let color_map: *mut uint8_t = (*xd)
        .plane[1 as core::ffi::c_int as usize]
        .color_index_map;
    let mut tokenonly_rd_stats: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    let mut plane_block_width: core::ffi::c_int = 0;
    let mut plane_block_height: core::ffi::c_int = 0;
    let mut rows: core::ffi::c_int = 0;
    let mut cols: core::ffi::c_int = 0;
    av1_get_block_dimensions(
        bsize,
        1 as core::ffi::c_int,
        xd,
        &raw mut plane_block_width,
        &raw mut plane_block_height,
        &raw mut rows,
        &raw mut cols,
    );
    (*mbmi).uv_mode = UV_DC_PRED as core::ffi::c_int as UV_PREDICTION_MODE;
    if (*seq_params).use_highbitdepth != 0 {
        let mut count_buf = core::mem::MaybeUninit::<[core::ffi::c_int; 4096]>::uninit();
        let mut count_buf_8bit = core::mem::MaybeUninit::<[core::ffi::c_int; 256]>::uninit();
        av1_count_colors_highbd(
            src_u,
            src_stride,
            rows,
            cols,
            (*seq_params).bit_depth as core::ffi::c_int,
            count_buf.as_mut_ptr() as *mut core::ffi::c_int,
            count_buf_8bit.as_mut_ptr() as *mut core::ffi::c_int,
            &raw mut colors_threshold_u,
            &raw mut colors_u,
        );
        av1_count_colors_highbd(
            src_v,
            src_stride,
            rows,
            cols,
            (*seq_params).bit_depth as core::ffi::c_int,
            count_buf.as_mut_ptr() as *mut core::ffi::c_int,
            count_buf_8bit.as_mut_ptr() as *mut core::ffi::c_int,
            &raw mut colors_threshold_v,
            &raw mut colors_v,
        );
    } else {
        let mut count_buf_0 = core::mem::MaybeUninit::<[core::ffi::c_int; 256]>::uninit();
        av1_count_colors(
            src_u,
            src_stride,
            rows,
            cols,
            count_buf_0.as_mut_ptr() as *mut core::ffi::c_int,
            &raw mut colors_u,
        );
        av1_count_colors(
            src_v,
            src_stride,
            rows,
            cols,
            count_buf_0.as_mut_ptr() as *mut core::ffi::c_int,
            &raw mut colors_v,
        );
        colors_threshold_u = colors_u;
        colors_threshold_v = colors_v;
    }
    let mut color_cache: [uint16_t; 16] = [0; 16];
    let n_cache: core::ffi::c_int = av1_get_palette_cache(
        xd,
        1 as core::ffi::c_int,
        color_cache.as_mut_ptr(),
    ) as core::ffi::c_int;
    colors_threshold = if colors_threshold_u > colors_threshold_v {
        colors_threshold_u
    } else {
        colors_threshold_v
    };
    if colors_threshold > 1 as core::ffi::c_int
        && colors_threshold <= 64 as core::ffi::c_int
    {
        let mut r: core::ffi::c_int = 0;
        let mut c: core::ffi::c_int = 0;
        let mut n: core::ffi::c_int = 0;
        let mut i: core::ffi::c_int = 0;
        let mut j: core::ffi::c_int = 0;
        let max_itr: core::ffi::c_int = 50 as core::ffi::c_int;
        let mut lb_u: core::ffi::c_int = 0;
        let mut ub_u: core::ffi::c_int = 0;
        let mut val_u: core::ffi::c_int = 0;
        let mut lb_v: core::ffi::c_int = 0;
        let mut ub_v: core::ffi::c_int = 0;
        let mut val_v: core::ffi::c_int = 0;
        let data: *mut int16_t = ((*(*x).palette_buffer).kmeans_data_buf).as_mut_ptr();
        let mut centroids: [int16_t; 16] = [0; 16];
        let mut src_u16: *mut uint16_t = ((src_u as uintptr_t) << 1 as core::ffi::c_int)
            as *mut uint16_t;
        let mut src_v16: *mut uint16_t = ((src_v as uintptr_t) << 1 as core::ffi::c_int)
            as *mut uint16_t;
        if (*seq_params).use_highbitdepth != 0 {
            lb_u = *src_u16.offset(0 as core::ffi::c_int as isize) as core::ffi::c_int;
            ub_u = *src_u16.offset(0 as core::ffi::c_int as isize) as core::ffi::c_int;
            lb_v = *src_v16.offset(0 as core::ffi::c_int as isize) as core::ffi::c_int;
            ub_v = *src_v16.offset(0 as core::ffi::c_int as isize) as core::ffi::c_int;
        } else {
            lb_u = *src_u.offset(0 as core::ffi::c_int as isize) as core::ffi::c_int;
            ub_u = *src_u.offset(0 as core::ffi::c_int as isize) as core::ffi::c_int;
            lb_v = *src_v.offset(0 as core::ffi::c_int as isize) as core::ffi::c_int;
            ub_v = *src_v.offset(0 as core::ffi::c_int as isize) as core::ffi::c_int;
        }
        r = 0 as core::ffi::c_int;
        while r < rows {
            c = 0 as core::ffi::c_int;
            while c < cols {
                if (*seq_params).use_highbitdepth != 0 {
                    val_u = *src_u16.offset((r * src_stride + c) as isize)
                        as core::ffi::c_int;
                    val_v = *src_v16.offset((r * src_stride + c) as isize)
                        as core::ffi::c_int;
                    *data.offset(((r * cols + c) * 2 as core::ffi::c_int) as isize) = val_u
                        as int16_t;
                    *data
                        .offset(
                            ((r * cols + c) * 2 as core::ffi::c_int
                                + 1 as core::ffi::c_int) as isize,
                        ) = val_v as int16_t;
                } else {
                    val_u = *src_u.offset((r * src_stride + c) as isize)
                        as core::ffi::c_int;
                    val_v = *src_v.offset((r * src_stride + c) as isize)
                        as core::ffi::c_int;
                    *data.offset(((r * cols + c) * 2 as core::ffi::c_int) as isize) = val_u
                        as int16_t;
                    *data
                        .offset(
                            ((r * cols + c) * 2 as core::ffi::c_int
                                + 1 as core::ffi::c_int) as isize,
                        ) = val_v as int16_t;
                }
                if val_u < lb_u {
                    lb_u = val_u;
                } else if val_u > ub_u {
                    ub_u = val_u;
                }
                if val_v < lb_v {
                    lb_v = val_v;
                } else if val_v > ub_v {
                    ub_v = val_v;
                }
                c += 1;
            }
            r += 1;
        }
        let colors: core::ffi::c_int = if colors_u > colors_v {
            colors_u
        } else {
            colors_v
        };
        let max_colors: core::ffi::c_int = if colors > PALETTE_MAX_SIZE {
            PALETTE_MAX_SIZE
        } else {
            colors
        };
        let mut current_block_95: u64;
        n = PALETTE_MIN_SIZE;
        while n <= max_colors {
            i = 0 as core::ffi::c_int;
            while i < n {
                centroids[(i * 2 as core::ffi::c_int) as usize] = (lb_u
                    + (2 as core::ffi::c_int * i + 1 as core::ffi::c_int) * (ub_u - lb_u)
                        / n / 2 as core::ffi::c_int) as int16_t;
                centroids[(i * 2 as core::ffi::c_int + 1 as core::ffi::c_int)
                    as usize] = (lb_v
                    + (2 as core::ffi::c_int * i + 1 as core::ffi::c_int) * (ub_v - lb_v)
                        / n / 2 as core::ffi::c_int) as int16_t;
                i += 1;
            }
            av1_k_means(
                data,
                centroids.as_mut_ptr(),
                color_map,
                rows * cols,
                n,
                2 as core::ffi::c_int,
                max_itr,
            );
            optimize_palette_colors(
                color_cache.as_mut_ptr(),
                n_cache,
                n,
                2 as core::ffi::c_int,
                centroids.as_mut_ptr(),
                (*(*cpi).common.seq_params).bit_depth as core::ffi::c_int,
            );
            i = 0 as core::ffi::c_int;
            while i < 2 as core::ffi::c_int * (n - 1 as core::ffi::c_int) {
                let mut min_idx: core::ffi::c_int = i;
                let mut min_val: core::ffi::c_int = centroids[i as usize]
                    as core::ffi::c_int;
                j = i + 2 as core::ffi::c_int;
                while j < 2 as core::ffi::c_int * n {
                    if (centroids[j as usize] as core::ffi::c_int) < min_val {
                        min_val = centroids[j as usize] as core::ffi::c_int;
                        min_idx = j;
                    }
                    j += 2 as core::ffi::c_int;
                }
                if min_idx != i {
                    let mut temp_u: core::ffi::c_int = centroids[i as usize]
                        as core::ffi::c_int;
                    let mut temp_v: core::ffi::c_int = centroids[(i
                        + 1 as core::ffi::c_int) as usize] as core::ffi::c_int;
                    centroids[i as usize] = centroids[min_idx as usize];
                    centroids[(i + 1 as core::ffi::c_int) as usize] = centroids[(min_idx
                        + 1 as core::ffi::c_int) as usize];
                    centroids[min_idx as usize] = temp_u as int16_t;
                    centroids[(min_idx + 1 as core::ffi::c_int) as usize] = temp_v
                        as int16_t;
                }
                i += 2 as core::ffi::c_int;
            }
            av1_calc_indices(
                data,
                centroids.as_mut_ptr(),
                color_map,
                rows * cols,
                n,
                2 as core::ffi::c_int,
            );
            extend_palette_color_map(
                color_map,
                cols,
                rows,
                plane_block_width,
                plane_block_height,
            );
            (*pmi).palette_size[1 as core::ffi::c_int as usize] = n as uint8_t;
            i = 1 as core::ffi::c_int;
            while i < 3 as core::ffi::c_int {
                j = 0 as core::ffi::c_int;
                while j < n {
                    if (*seq_params).use_highbitdepth != 0 {
                        (*pmi).palette_colors[(i * PALETTE_MAX_SIZE + j) as usize] = clip_pixel_highbd(
                            centroids[(j * 2 as core::ffi::c_int + i
                                - 1 as core::ffi::c_int) as usize] as core::ffi::c_int,
                            (*seq_params).bit_depth as core::ffi::c_int,
                        );
                    } else {
                        (*pmi).palette_colors[(i * PALETTE_MAX_SIZE + j) as usize] = clip_pixel(
                            centroids[(j * 2 as core::ffi::c_int + i
                                - 1 as core::ffi::c_int) as usize] as core::ffi::c_int,
                        ) as uint16_t;
                    }
                    j += 1;
                }
                i += 1;
            }
            if (*cpi).sf.intra_sf.early_term_chroma_palette_size_search != 0 {
                let palette_mode_rate: core::ffi::c_int = intra_mode_info_cost_uv(
                    cpi,
                    x,
                    mbmi,
                    bsize,
                    dc_mode_cost,
                ) as core::ffi::c_int;
                let header_rd: int64_t = (palette_mode_rate as int64_t
                    * (*x).rdmult as int64_t
                    + ((1 as core::ffi::c_int) << 9 as core::ffi::c_int
                        >> 1 as core::ffi::c_int) as int64_t >> 9 as core::ffi::c_int)
                    + (0 as core::ffi::c_int * ((1 as core::ffi::c_int) << RDDIV_BITS))
                        as int64_t;
                if header_rd >= *best_rd {
                    break;
                }
                av1_txfm_uvrd(cpi, x, &raw mut tokenonly_rd_stats, bsize, *best_rd);
                if tokenonly_rd_stats.rate == INT_MAX {
                    current_block_95 = 0;
                } else {
                    this_rate = tokenonly_rd_stats.rate + palette_mode_rate;
                    current_block_95 = 1;
                }
            } else {
                av1_txfm_uvrd(cpi, x, &raw mut tokenonly_rd_stats, bsize, *best_rd);
                if tokenonly_rd_stats.rate == INT_MAX {
                    current_block_95 = 0;
                } else {
                    this_rate = tokenonly_rd_stats.rate
                        + intra_mode_info_cost_uv(cpi, x, mbmi, bsize, dc_mode_cost);
                    current_block_95 = 1;
                }
            }
            match current_block_95 {
                1 => {
                    this_rd = (this_rate as int64_t * (*x).rdmult as int64_t
                        + ((1 as core::ffi::c_int) << 9 as core::ffi::c_int
                            >> 1 as core::ffi::c_int) as int64_t
                        >> 9 as core::ffi::c_int)
                        + tokenonly_rd_stats.dist
                            * ((1 as core::ffi::c_int) << RDDIV_BITS) as int64_t;
                    if this_rd < *best_rd {
                        *best_rd = this_rd;
                        *best_mbmi = *mbmi;
                        memcpy(
                            best_palette_color_map as *mut core::ffi::c_void,
                            color_map as *const core::ffi::c_void,
                            ((plane_block_width * plane_block_height) as size_t)
                                .wrapping_mul(::core::mem::size_of::<uint8_t>() as size_t),
                        );
                        *rate = this_rate;
                        *distortion = tokenonly_rd_stats.dist;
                        *rate_tokenonly = tokenonly_rd_stats.rate;
                        *skippable = tokenonly_rd_stats.skip_txfm;
                    }
                }
                _ => {}
            }
            n += 1;
        }
    }
    if (*best_mbmi).palette_mode_info.palette_size[1 as core::ffi::c_int as usize]
        as core::ffi::c_int > 0 as core::ffi::c_int
    {
        memcpy(
            color_map as *mut core::ffi::c_void,
            best_palette_color_map as *const core::ffi::c_void,
            ((plane_block_width * plane_block_height) as size_t)
                .wrapping_mul(::core::mem::size_of::<uint8_t>() as size_t),
        );
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_restore_uv_color_map")]
pub unsafe extern "C-unwind" fn av1_restore_uv_color_map(
    mut cpi: *const AV1_COMP,
    mut x: *mut MACROBLOCK,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0 as core::ffi::c_int as isize);
    let pmi: *mut PALETTE_MODE_INFO = &raw mut (*mbmi).palette_mode_info;
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    let mut src_stride: core::ffi::c_int = (*x)
        .plane[1 as core::ffi::c_int as usize]
        .src
        .stride;
    let src_u: *const uint8_t = (*x).plane[1 as core::ffi::c_int as usize].src.buf;
    let src_v: *const uint8_t = (*x).plane[2 as core::ffi::c_int as usize].src.buf;
    let data: *mut int16_t = ((*(*x).palette_buffer).kmeans_data_buf).as_mut_ptr();
    let mut centroids: [int16_t; 16] = [0; 16];
    let color_map: *mut uint8_t = (*xd)
        .plane[1 as core::ffi::c_int as usize]
        .color_index_map;
    let mut r: core::ffi::c_int = 0;
    let mut c: core::ffi::c_int = 0;
    let src_u16: *const uint16_t = ((src_u as uintptr_t) << 1 as core::ffi::c_int)
        as *mut uint16_t;
    let src_v16: *const uint16_t = ((src_v as uintptr_t) << 1 as core::ffi::c_int)
        as *mut uint16_t;
    let mut plane_block_width: core::ffi::c_int = 0;
    let mut plane_block_height: core::ffi::c_int = 0;
    let mut rows: core::ffi::c_int = 0;
    let mut cols: core::ffi::c_int = 0;
    av1_get_block_dimensions(
        bsize,
        1 as core::ffi::c_int,
        xd,
        &raw mut plane_block_width,
        &raw mut plane_block_height,
        &raw mut rows,
        &raw mut cols,
    );
    r = 0 as core::ffi::c_int;
    while r < rows {
        c = 0 as core::ffi::c_int;
        while c < cols {
            if (*(*cpi).common.seq_params).use_highbitdepth != 0 {
                *data.offset(((r * cols + c) * 2 as core::ffi::c_int) as isize) = *src_u16
                    .offset((r * src_stride + c) as isize) as int16_t;
                *data
                    .offset(
                        ((r * cols + c) * 2 as core::ffi::c_int + 1 as core::ffi::c_int)
                            as isize,
                    ) = *src_v16.offset((r * src_stride + c) as isize) as int16_t;
            } else {
                *data.offset(((r * cols + c) * 2 as core::ffi::c_int) as isize) = *src_u
                    .offset((r * src_stride + c) as isize) as int16_t;
                *data
                    .offset(
                        ((r * cols + c) * 2 as core::ffi::c_int + 1 as core::ffi::c_int)
                            as isize,
                    ) = *src_v.offset((r * src_stride + c) as isize) as int16_t;
            }
            c += 1;
        }
        r += 1;
    }
    r = 1 as core::ffi::c_int;
    while r < 3 as core::ffi::c_int {
        c = 0 as core::ffi::c_int;
        while c < (*pmi).palette_size[1 as core::ffi::c_int as usize] as core::ffi::c_int
        {
            centroids[(c * 2 as core::ffi::c_int + r - 1 as core::ffi::c_int)
                as usize] = (*pmi).palette_colors[(r * PALETTE_MAX_SIZE + c) as usize]
                as int16_t;
            c += 1;
        }
        r += 1;
    }
    av1_calc_indices(
        data,
        centroids.as_mut_ptr(),
        color_map,
        rows * cols,
        (*pmi).palette_size[1 as core::ffi::c_int as usize] as core::ffi::c_int,
        2 as core::ffi::c_int,
    );
    extend_palette_color_map(
        color_map,
        cols,
        rows,
        plane_block_width,
        plane_block_height,
    );
}
#[inline]
unsafe extern "C-unwind" fn write_uniform_cost(
    mut n: core::ffi::c_int,
    mut v: core::ffi::c_int,
) -> core::ffi::c_int {
    let l: core::ffi::c_int = get_unsigned_bits(n as core::ffi::c_uint)
        as core::ffi::c_int;
    let m: core::ffi::c_int = ((1 as core::ffi::c_int) << l) - n;
    if l == 0 as core::ffi::c_int {
        return 0 as core::ffi::c_int;
    }
    if v < m {
        return (l - 1 as core::ffi::c_int)
            * ((1 as core::ffi::c_int) << AV1_PROB_COST_SHIFT)
    } else {
        return l * ((1 as core::ffi::c_int) << AV1_PROB_COST_SHIFT)
    };
}
#[inline]
unsafe extern "C-unwind" fn intra_mode_info_cost_y(
    mut cpi: *const AV1_COMP,
    mut x: *const MACROBLOCK,
    mut mbmi: *const MB_MODE_INFO,
    mut bsize: BLOCK_SIZE,
    mut mode_cost: core::ffi::c_int,
    mut discount_color_cost: core::ffi::c_int,
) -> core::ffi::c_int {
    let mut total_rate: core::ffi::c_int = mode_cost;
    let mut mode_costs: *const ModeCosts = &(*x).mode_costs;
    let use_palette: core::ffi::c_int = ((*mbmi)
        .palette_mode_info
        .palette_size[0 as core::ffi::c_int as usize] as core::ffi::c_int
        > 0 as core::ffi::c_int) as core::ffi::c_int;
    let use_filter_intra: core::ffi::c_int = (*mbmi)
        .filter_intra_mode_info
        .use_filter_intra as core::ffi::c_int;
    let use_intrabc: core::ffi::c_int = (*mbmi).use_intrabc() as core::ffi::c_int;
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(((*mbmi).mode as core::ffi::c_int != DC_PRED as core::ffi::c_int)
            as core::ffi::c_int + use_palette + use_intrabc + use_filter_intra
            <= 1 as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"((mbmi->mode != DC_PRED) + use_palette + use_intrabc + use_filter_intra) <= 1\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/intra_mode_search_utils.h\0" as *const u8
                as *const core::ffi::c_char,
            516 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 23],
                [core::ffi::c_char; 23],
            >(*b"intra_mode_info_cost_y\0"))
                .as_ptr(),
        );
    } else {};
    let try_palette: core::ffi::c_int = av1_allow_palette(
        (*cpi).common.features.allow_screen_content_tools as core::ffi::c_int,
        (*mbmi).bsize,
    ) as core::ffi::c_int;
    if try_palette != 0
        && (*mbmi).mode as core::ffi::c_int == DC_PRED as core::ffi::c_int
    {
        let mut xd: *const MACROBLOCKD = &(*x).e_mbd;
        let bsize_ctx: core::ffi::c_int = av1_get_palette_bsize_ctx(bsize)
            as core::ffi::c_int;
        let mode_ctx: core::ffi::c_int = av1_get_palette_mode_ctx(xd)
            as core::ffi::c_int;
        total_rate
            += (*mode_costs)
                .palette_y_mode_cost[bsize_ctx
                as usize][mode_ctx as usize][use_palette as usize];
        if use_palette != 0 {
            let color_map: *const uint8_t = (*xd)
                .plane[0 as core::ffi::c_int as usize]
                .color_index_map;
            let mut block_width: core::ffi::c_int = 0;
            let mut block_height: core::ffi::c_int = 0;
            let mut rows: core::ffi::c_int = 0;
            let mut cols: core::ffi::c_int = 0;
            av1_get_block_dimensions(
                bsize,
                0 as core::ffi::c_int,
                xd,
                &raw mut block_width,
                &raw mut block_height,
                &raw mut rows,
                &raw mut cols,
            );
            let plt_size: core::ffi::c_int = (*mbmi)
                .palette_mode_info
                .palette_size[0 as core::ffi::c_int as usize] as core::ffi::c_int;
            let mut palette_mode_cost: core::ffi::c_int = (*mode_costs)
                .palette_y_size_cost[bsize_ctx
                as usize][(plt_size - PALETTE_MIN_SIZE) as usize]
                + write_uniform_cost(
                    plt_size,
                    *color_map.offset(0 as core::ffi::c_int as isize) as core::ffi::c_int,
                );
            let mut color_cache: [uint16_t; 16] = [0; 16];
            let n_cache: core::ffi::c_int = av1_get_palette_cache(
                xd,
                0 as core::ffi::c_int,
                color_cache.as_mut_ptr(),
            ) as core::ffi::c_int;
            palette_mode_cost
                += av1_palette_color_cost_y(
                    &(*mbmi).palette_mode_info,
                    color_cache.as_mut_ptr(),
                    n_cache,
                    (*(*cpi).common.seq_params).bit_depth as core::ffi::c_int,
                );
            if discount_color_cost == 0 {
                palette_mode_cost
                    += av1_cost_color_map(
                        x,
                        0 as core::ffi::c_int,
                        bsize,
                        (*mbmi).tx_size,
                        PALETTE_MAP as core::ffi::c_int as COLOR_MAP_TYPE,
                    );
            }
            total_rate += palette_mode_cost;
        }
    }
    if av1_filter_intra_allowed(&(*cpi).common, mbmi) != 0 {
        total_rate
            += (*mode_costs)
                .filter_intra_cost[(*mbmi).bsize as usize][use_filter_intra as usize];
        if use_filter_intra != 0 {
            total_rate
                += (*mode_costs)
                    .filter_intra_mode_cost[(*mbmi)
                    .filter_intra_mode_info
                    .filter_intra_mode as usize];
        }
    }
    if av1_is_directional_mode((*mbmi).mode) != 0 {
        if av1_use_angle_delta(bsize) != 0 {
            total_rate
                += (*mode_costs)
                    .angle_delta_cost[((*mbmi).mode as core::ffi::c_int
                    - V_PRED as core::ffi::c_int)
                    as usize][(MAX_ANGLE_DELTA
                    + (*mbmi).angle_delta[PLANE_TYPE_Y as core::ffi::c_int as usize]
                        as core::ffi::c_int) as usize];
        }
    }
    if av1_allow_intrabc(&(*cpi).common) != 0 {
        total_rate += (*mode_costs).intrabc_cost[use_intrabc as usize];
    }
    return total_rate;
}
#[inline]
unsafe extern "C-unwind" fn intra_mode_info_cost_uv(
    mut cpi: *const AV1_COMP,
    mut x: *const MACROBLOCK,
    mut mbmi: *const MB_MODE_INFO,
    mut bsize: BLOCK_SIZE,
    mut mode_cost: core::ffi::c_int,
) -> core::ffi::c_int {
    let mut total_rate: core::ffi::c_int = mode_cost;
    let mut mode_costs: *const ModeCosts = &(*x).mode_costs;
    let use_palette: core::ffi::c_int = ((*mbmi)
        .palette_mode_info
        .palette_size[1 as core::ffi::c_int as usize] as core::ffi::c_int
        > 0 as core::ffi::c_int) as core::ffi::c_int;
    let uv_mode: UV_PREDICTION_MODE = (*mbmi).uv_mode;
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !((uv_mode as core::ffi::c_int != UV_DC_PRED as core::ffi::c_int)
            as core::ffi::c_int + use_palette + (*mbmi).use_intrabc() as core::ffi::c_int
            <= 1 as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"((uv_mode != UV_DC_PRED) + use_palette + mbmi->use_intrabc) <= 1\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/intra_mode_search_utils.h\0" as *const u8
                as *const core::ffi::c_char,
            581 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 24],
                [core::ffi::c_char; 24],
            >(*b"intra_mode_info_cost_uv\0"))
                .as_ptr(),
        );
    } else {};
    let try_palette: core::ffi::c_int = av1_allow_palette(
        (*cpi).common.features.allow_screen_content_tools as core::ffi::c_int,
        (*mbmi).bsize,
    ) as core::ffi::c_int;
    if try_palette != 0 && uv_mode as core::ffi::c_int == UV_DC_PRED as core::ffi::c_int
    {
        let mut pmi: *const PALETTE_MODE_INFO = &(*mbmi).palette_mode_info;
        total_rate
            += (*mode_costs)
                .palette_uv_mode_cost[((*pmi)
                .palette_size[0 as core::ffi::c_int as usize] as core::ffi::c_int
                > 0 as core::ffi::c_int) as core::ffi::c_int
                as usize][use_palette as usize];
        if use_palette != 0 {
            let bsize_ctx: core::ffi::c_int = av1_get_palette_bsize_ctx(bsize)
                as core::ffi::c_int;
            let plt_size: core::ffi::c_int = (*pmi)
                .palette_size[1 as core::ffi::c_int as usize] as core::ffi::c_int;
            let mut xd: *const MACROBLOCKD = &(*x).e_mbd;
            let color_map: *const uint8_t = (*xd)
                .plane[1 as core::ffi::c_int as usize]
                .color_index_map;
            let mut palette_mode_cost: core::ffi::c_int = (*mode_costs)
                .palette_uv_size_cost[bsize_ctx
                as usize][(plt_size - PALETTE_MIN_SIZE) as usize]
                + write_uniform_cost(
                    plt_size,
                    *color_map.offset(0 as core::ffi::c_int as isize) as core::ffi::c_int,
                );
            let mut color_cache: [uint16_t; 16] = [0; 16];
            let n_cache: core::ffi::c_int = av1_get_palette_cache(
                xd,
                1 as core::ffi::c_int,
                color_cache.as_mut_ptr(),
            ) as core::ffi::c_int;
            palette_mode_cost
                += av1_palette_color_cost_uv(
                    pmi,
                    color_cache.as_mut_ptr(),
                    n_cache,
                    (*(*cpi).common.seq_params).bit_depth as core::ffi::c_int,
                );
            palette_mode_cost
                += av1_cost_color_map(
                    x,
                    1 as core::ffi::c_int,
                    bsize,
                    (*mbmi).tx_size,
                    PALETTE_MAP as core::ffi::c_int as COLOR_MAP_TYPE,
                );
            total_rate += palette_mode_cost;
        }
    }
    let intra_mode: PREDICTION_MODE = get_uv_mode(uv_mode) as PREDICTION_MODE;
    if av1_is_directional_mode(intra_mode) != 0 {
        if av1_use_angle_delta(bsize) != 0 {
            total_rate
                += (*mode_costs)
                    .angle_delta_cost[(intra_mode as core::ffi::c_int
                    - V_PRED as core::ffi::c_int)
                    as usize][((*mbmi)
                    .angle_delta[PLANE_TYPE_UV as core::ffi::c_int as usize]
                    as core::ffi::c_int + MAX_ANGLE_DELTA) as usize];
        }
    }
    return total_rate;
}
#[inline]
unsafe extern "C-unwind" fn lcg_rand16(mut state: *mut uint32_t) -> uint32_t {
    return (lcg_next(state))
        .wrapping_div(65536 as uint32_t)
        .wrapping_rem(32768 as uint32_t);
}
#[inline]
unsafe extern "C-unwind" fn tx_size_cost(
    x: *const MACROBLOCK,
    mut bsize: BLOCK_SIZE,
    mut tx_size: TX_SIZE,
) -> core::ffi::c_int {
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(bsize as core::ffi::c_int
            == (**((*x).e_mbd.mi).offset(0 as core::ffi::c_int as isize)).bsize
                as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"bsize == x->e_mbd.mi[0]->bsize\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.h\0" as *const u8
                as *const core::ffi::c_char,
            38 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 13],
                [core::ffi::c_char; 13],
            >(*b"tx_size_cost\0"))
                .as_ptr(),
        );
    } else {};
    if (*x).txfm_search_params.tx_mode_search_type as core::ffi::c_int
        != TX_MODE_SELECT as core::ffi::c_int || block_signals_txsize(bsize) == 0
    {
        return 0 as core::ffi::c_int;
    }
    let tx_size_cat: int32_t = bsize_to_tx_size_cat(bsize) as int32_t;
    let depth: core::ffi::c_int = tx_size_to_depth(tx_size, bsize) as core::ffi::c_int;
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let tx_size_ctx: core::ffi::c_int = get_tx_size_context(xd) as core::ffi::c_int;
    return (*x)
        .mode_costs
        .tx_size_cost[tx_size_cat as usize][tx_size_ctx as usize][depth as usize];
}
pub const true_0: core::ffi::c_int = 1 as core::ffi::c_int;
pub const false_0: core::ffi::c_int = 0 as core::ffi::c_int;
unsafe extern "C-unwind" fn calc_dist_dim1(
    mut p1: *const int16_t,
    mut p2: *const int16_t,
) -> core::ffi::c_int {
    return abs(
        *p1.offset(0 as core::ffi::c_int as isize) as core::ffi::c_int
            - *p2.offset(0 as core::ffi::c_int as isize) as core::ffi::c_int,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_calc_indices_dim1_c")]
pub unsafe extern "C-unwind" fn av1_calc_indices_dim1_c(
    mut data: *const int16_t,
    mut centroids: *const int16_t,
    mut indices: *mut uint8_t,
    mut dist: *mut int64_t,
    mut n: core::ffi::c_int,
    mut k: core::ffi::c_int,
) {
    if !dist.is_null() {
        *dist = 0 as int64_t;
    }
    let mut i: core::ffi::c_int = 0 as core::ffi::c_int;
    while i < n {
        let mut min_dist: core::ffi::c_int = calc_dist_dim1(
            data.offset((i * AV1_K_MEANS_DIM) as isize),
            centroids,
        );
        *indices.offset(i as isize) = 0 as uint8_t;
        let mut j: core::ffi::c_int = 1 as core::ffi::c_int;
        while j < k {
            let this_dist: core::ffi::c_int = calc_dist_dim1(
                data.offset((i * AV1_K_MEANS_DIM) as isize),
                centroids.offset((j * AV1_K_MEANS_DIM) as isize),
            ) as core::ffi::c_int;
            if this_dist < min_dist {
                min_dist = this_dist;
                *indices.offset(i as isize) = j as uint8_t;
            }
            j += 1;
        }
        if !dist.is_null() {
            *dist += (min_dist * min_dist) as int64_t;
        }
        i += 1;
    }
}
unsafe extern "C-unwind" fn calc_centroids_dim1(
    mut data: *const int16_t,
    mut centroids: *mut int16_t,
    mut indices: *const uint8_t,
    mut n: core::ffi::c_int,
    mut k: core::ffi::c_int,
) {
    let mut i: core::ffi::c_int = 0;
    let mut j: core::ffi::c_int = 0;
    let mut count: [core::ffi::c_int; 8] = [0 as core::ffi::c_int; 8];
    let mut centroids_sum: [core::ffi::c_int; 8] = [0; 8];
    let mut rand_state: core::ffi::c_uint = *data.offset(0 as core::ffi::c_int as isize)
        as core::ffi::c_uint;
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(n <= 32768 as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"n <= 32768\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/k_means_template.h\0" as *const u8
                as *const core::ffi::c_char,
            79 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 20],
                [core::ffi::c_char; 20],
            >(*b"calc_centroids_dim1\0"))
                .as_ptr(),
        );
    } else {};
    memset(
        centroids_sum.as_mut_ptr() as *mut core::ffi::c_void,
        0 as core::ffi::c_int,
        (::core::mem::size_of::<core::ffi::c_int>() as size_t)
            .wrapping_mul(k as size_t)
            .wrapping_mul(AV1_K_MEANS_DIM as size_t),
    );
    i = 0 as core::ffi::c_int;
    while i < n {
        let index: core::ffi::c_int = *indices.offset(i as isize) as core::ffi::c_int;
        if cfg!(debug_assertions) as core::ffi::c_int != 0 && !(index < k) {
            crate::platform::ferrisma_assert_fail(
                b"index < k\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/k_means_template.h\0" as *const u8
                    as *const core::ffi::c_char,
                84 as core::ffi::c_uint,
                (::core::mem::transmute::<
                    [u8; 20],
                    [core::ffi::c_char; 20],
                >(*b"calc_centroids_dim1\0"))
                    .as_ptr(),
            );
        } else {};
        count[index as usize] += 1;
        j = 0 as core::ffi::c_int;
        while j < AV1_K_MEANS_DIM {
            centroids_sum[(index * AV1_K_MEANS_DIM + j) as usize]
                += *data.offset((i * AV1_K_MEANS_DIM + j) as isize) as core::ffi::c_int;
            j += 1;
        }
        i += 1;
    }
    i = 0 as core::ffi::c_int;
    while i < k {
        if count[i as usize] == 0 as core::ffi::c_int {
            memcpy(
                centroids.offset((i * AV1_K_MEANS_DIM) as isize)
                    as *mut core::ffi::c_void,
                data
                    .offset(
                        (lcg_rand16(&raw mut rand_state))
                            .wrapping_rem(n as uint32_t)
                            .wrapping_mul(AV1_K_MEANS_DIM as uint32_t) as isize,
                    ) as *const core::ffi::c_void,
                (::core::mem::size_of::<int16_t>() as size_t)
                    .wrapping_mul(AV1_K_MEANS_DIM as size_t),
            );
        } else {
            j = 0 as core::ffi::c_int;
            while j < AV1_K_MEANS_DIM {
                *centroids.offset((i * AV1_K_MEANS_DIM + j) as isize) = ((centroids_sum[(i
                    * 1 as core::ffi::c_int + j) as usize]
                    + (count[i as usize] >> 1 as core::ffi::c_int)) / count[i as usize])
                    as int16_t;
                j += 1;
            }
        }
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_k_means_dim1")]
pub unsafe extern "C-unwind" fn av1_k_means_dim1(
    mut data: *const int16_t,
    mut centroids: *mut int16_t,
    mut indices: *mut uint8_t,
    mut n: core::ffi::c_int,
    mut k: core::ffi::c_int,
    mut max_itr: core::ffi::c_int,
) {
    let mut centroids_tmp: [int16_t; 8] = [0; 8];
    let mut indices_tmp = core::mem::MaybeUninit::<[uint8_t; 4096]>::uninit();
    let mut meta_centroids: [*mut int16_t; 2] = [centroids, centroids_tmp.as_mut_ptr()];
    let mut meta_indices: [*mut uint8_t; 2] = [indices, indices_tmp.as_mut_ptr() as *mut uint8_t];
    let mut i: core::ffi::c_int = 0;
    let mut l: core::ffi::c_int = 0 as core::ffi::c_int;
    let mut prev_l: core::ffi::c_int = 0;
    let mut best_l: core::ffi::c_int = 0 as core::ffi::c_int;
    let mut this_dist: int64_t = 0;
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(n <= 64 as core::ffi::c_int * 64 as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"n <= MAX_PALETTE_BLOCK_WIDTH * MAX_PALETTE_BLOCK_HEIGHT\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/k_means_template.h\0" as *const u8
                as *const core::ffi::c_char,
            115 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 17],
                [core::ffi::c_char; 17],
            >(*b"av1_k_means_dim1\0"))
                .as_ptr(),
        );
    } else {};
    av1_calc_indices_dim1_c(data, centroids, indices, &raw mut this_dist, n, k);
    i = 0 as core::ffi::c_int;
    while i < max_itr {
        let prev_dist: int64_t = this_dist;
        prev_l = l;
        l = if l == 1 as core::ffi::c_int {
            0 as core::ffi::c_int
        } else {
            1 as core::ffi::c_int
        };
        calc_centroids_dim1(
            data,
            meta_centroids[l as usize],
            meta_indices[prev_l as usize],
            n,
            k,
        );
        if memcmp(
            meta_centroids[l as usize] as *const core::ffi::c_void,
            meta_centroids[prev_l as usize] as *const core::ffi::c_void,
            (::core::mem::size_of::<int16_t>() as size_t)
                .wrapping_mul(k as size_t)
                .wrapping_mul(AV1_K_MEANS_DIM as size_t),
        ) == 0
        {
            break;
        }
        av1_calc_indices_dim1_c(
            data,
            meta_centroids[l as usize],
            meta_indices[l as usize],
            &raw mut this_dist,
            n,
            k,
        );
        if this_dist > prev_dist {
            best_l = prev_l;
            break;
        } else {
            i += 1;
        }
    }
    if i == max_itr {
        best_l = l;
    }
    if best_l != 0 as core::ffi::c_int {
        memcpy(
            centroids as *mut core::ffi::c_void,
            meta_centroids[1 as core::ffi::c_int as usize] as *const core::ffi::c_void,
            (::core::mem::size_of::<int16_t>() as size_t)
                .wrapping_mul(k as size_t)
                .wrapping_mul(AV1_K_MEANS_DIM as size_t),
        );
        memcpy(
            indices as *mut core::ffi::c_void,
            meta_indices[1 as core::ffi::c_int as usize] as *const core::ffi::c_void,
            (::core::mem::size_of::<uint8_t>() as size_t).wrapping_mul(n as size_t),
        );
    }
}
unsafe extern "C-unwind" fn calc_dist_dim2(
    mut p1: *const int16_t,
    mut p2: *const int16_t,
) -> core::ffi::c_int {
    let mut dist: core::ffi::c_int = 0 as core::ffi::c_int;
    let mut i: core::ffi::c_int = 0 as core::ffi::c_int;
    while i < AV1_K_MEANS_DIM_0 {
        let diff: core::ffi::c_int = *p1.offset(i as isize) as core::ffi::c_int
            - *p2.offset(i as isize) as core::ffi::c_int;
        dist += diff * diff;
        i += 1;
    }
    return dist;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_calc_indices_dim2_c")]
pub unsafe extern "C-unwind" fn av1_calc_indices_dim2_c(
    mut data: *const int16_t,
    mut centroids: *const int16_t,
    mut indices: *mut uint8_t,
    mut dist: *mut int64_t,
    mut n: core::ffi::c_int,
    mut k: core::ffi::c_int,
) {
    if !dist.is_null() {
        *dist = 0 as int64_t;
    }
    let mut i: core::ffi::c_int = 0 as core::ffi::c_int;
    while i < n {
        let mut min_dist: core::ffi::c_int = calc_dist_dim2(
            data.offset((i * AV1_K_MEANS_DIM_0) as isize),
            centroids,
        );
        *indices.offset(i as isize) = 0 as uint8_t;
        let mut j: core::ffi::c_int = 1 as core::ffi::c_int;
        while j < k {
            let this_dist: core::ffi::c_int = calc_dist_dim2(
                data.offset((i * AV1_K_MEANS_DIM_0) as isize),
                centroids.offset((j * AV1_K_MEANS_DIM_0) as isize),
            ) as core::ffi::c_int;
            if this_dist < min_dist {
                min_dist = this_dist;
                *indices.offset(i as isize) = j as uint8_t;
            }
            j += 1;
        }
        if !dist.is_null() {
            *dist += min_dist as int64_t;
        }
        i += 1;
    }
}
unsafe extern "C-unwind" fn calc_centroids_dim2(
    mut data: *const int16_t,
    mut centroids: *mut int16_t,
    mut indices: *const uint8_t,
    mut n: core::ffi::c_int,
    mut k: core::ffi::c_int,
) {
    let mut i: core::ffi::c_int = 0;
    let mut j: core::ffi::c_int = 0;
    let mut count: [core::ffi::c_int; 8] = [0 as core::ffi::c_int; 8];
    let mut centroids_sum: [core::ffi::c_int; 16] = [0; 16];
    let mut rand_state: core::ffi::c_uint = *data.offset(0 as core::ffi::c_int as isize)
        as core::ffi::c_uint;
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(n <= 32768 as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"n <= 32768\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/k_means_template.h\0" as *const u8
                as *const core::ffi::c_char,
            79 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 20],
                [core::ffi::c_char; 20],
            >(*b"calc_centroids_dim2\0"))
                .as_ptr(),
        );
    } else {};
    memset(
        centroids_sum.as_mut_ptr() as *mut core::ffi::c_void,
        0 as core::ffi::c_int,
        (::core::mem::size_of::<core::ffi::c_int>() as size_t)
            .wrapping_mul(k as size_t)
            .wrapping_mul(AV1_K_MEANS_DIM_0 as size_t),
    );
    i = 0 as core::ffi::c_int;
    while i < n {
        let index: core::ffi::c_int = *indices.offset(i as isize) as core::ffi::c_int;
        if cfg!(debug_assertions) as core::ffi::c_int != 0 && !(index < k) {
            crate::platform::ferrisma_assert_fail(
                b"index < k\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/k_means_template.h\0" as *const u8
                    as *const core::ffi::c_char,
                84 as core::ffi::c_uint,
                (::core::mem::transmute::<
                    [u8; 20],
                    [core::ffi::c_char; 20],
                >(*b"calc_centroids_dim2\0"))
                    .as_ptr(),
            );
        } else {};
        count[index as usize] += 1;
        j = 0 as core::ffi::c_int;
        while j < AV1_K_MEANS_DIM_0 {
            centroids_sum[(index * AV1_K_MEANS_DIM_0 + j) as usize]
                += *data.offset((i * AV1_K_MEANS_DIM_0 + j) as isize)
                    as core::ffi::c_int;
            j += 1;
        }
        i += 1;
    }
    i = 0 as core::ffi::c_int;
    while i < k {
        if count[i as usize] == 0 as core::ffi::c_int {
            memcpy(
                centroids.offset((i * AV1_K_MEANS_DIM_0) as isize)
                    as *mut core::ffi::c_void,
                data
                    .offset(
                        (lcg_rand16(&raw mut rand_state))
                            .wrapping_rem(n as uint32_t)
                            .wrapping_mul(AV1_K_MEANS_DIM_0 as uint32_t) as isize,
                    ) as *const core::ffi::c_void,
                (::core::mem::size_of::<int16_t>() as size_t)
                    .wrapping_mul(AV1_K_MEANS_DIM_0 as size_t),
            );
        } else {
            j = 0 as core::ffi::c_int;
            while j < AV1_K_MEANS_DIM_0 {
                *centroids.offset((i * AV1_K_MEANS_DIM_0 + j) as isize) = ((centroids_sum[(i
                    * 2 as core::ffi::c_int + j) as usize]
                    + (count[i as usize] >> 1 as core::ffi::c_int)) / count[i as usize])
                    as int16_t;
                j += 1;
            }
        }
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_k_means_dim2")]
pub unsafe extern "C-unwind" fn av1_k_means_dim2(
    mut data: *const int16_t,
    mut centroids: *mut int16_t,
    mut indices: *mut uint8_t,
    mut n: core::ffi::c_int,
    mut k: core::ffi::c_int,
    mut max_itr: core::ffi::c_int,
) {
    let mut centroids_tmp: [int16_t; 16] = [0; 16];
    let mut indices_tmp = core::mem::MaybeUninit::<[uint8_t; 4096]>::uninit();
    let mut meta_centroids: [*mut int16_t; 2] = [centroids, centroids_tmp.as_mut_ptr()];
    let mut meta_indices: [*mut uint8_t; 2] = [indices, indices_tmp.as_mut_ptr() as *mut uint8_t];
    let mut i: core::ffi::c_int = 0;
    let mut l: core::ffi::c_int = 0 as core::ffi::c_int;
    let mut prev_l: core::ffi::c_int = 0;
    let mut best_l: core::ffi::c_int = 0 as core::ffi::c_int;
    let mut this_dist: int64_t = 0;
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(n <= 64 as core::ffi::c_int * 64 as core::ffi::c_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"n <= MAX_PALETTE_BLOCK_WIDTH * MAX_PALETTE_BLOCK_HEIGHT\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/k_means_template.h\0" as *const u8
                as *const core::ffi::c_char,
            115 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 17],
                [core::ffi::c_char; 17],
            >(*b"av1_k_means_dim2\0"))
                .as_ptr(),
        );
    } else {};
    av1_calc_indices_dim2_c(data, centroids, indices, &raw mut this_dist, n, k);
    i = 0 as core::ffi::c_int;
    while i < max_itr {
        let prev_dist: int64_t = this_dist;
        prev_l = l;
        l = if l == 1 as core::ffi::c_int {
            0 as core::ffi::c_int
        } else {
            1 as core::ffi::c_int
        };
        calc_centroids_dim2(
            data,
            meta_centroids[l as usize],
            meta_indices[prev_l as usize],
            n,
            k,
        );
        if memcmp(
            meta_centroids[l as usize] as *const core::ffi::c_void,
            meta_centroids[prev_l as usize] as *const core::ffi::c_void,
            (::core::mem::size_of::<int16_t>() as size_t)
                .wrapping_mul(k as size_t)
                .wrapping_mul(AV1_K_MEANS_DIM_0 as size_t),
        ) == 0
        {
            break;
        }
        av1_calc_indices_dim2_c(
            data,
            meta_centroids[l as usize],
            meta_indices[l as usize],
            &raw mut this_dist,
            n,
            k,
        );
        if this_dist > prev_dist {
            best_l = prev_l;
            break;
        } else {
            i += 1;
        }
    }
    if i == max_itr {
        best_l = l;
    }
    if best_l != 0 as core::ffi::c_int {
        memcpy(
            centroids as *mut core::ffi::c_void,
            meta_centroids[1 as core::ffi::c_int as usize] as *const core::ffi::c_void,
            (::core::mem::size_of::<int16_t>() as size_t)
                .wrapping_mul(k as size_t)
                .wrapping_mul(AV1_K_MEANS_DIM_0 as size_t),
        );
        memcpy(
            indices as *mut core::ffi::c_void,
            meta_indices[1 as core::ffi::c_int as usize] as *const core::ffi::c_void,
            (::core::mem::size_of::<uint8_t>() as size_t).wrapping_mul(n as size_t),
        );
    }
}
pub const __INT_MAX__: core::ffi::c_int = 2147483647 as core::ffi::c_int;
pub const INT_MAX: core::ffi::c_int = __INT_MAX__;

extern "C" {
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
    fn memcpy(
        destination: *mut core::ffi::c_void,
        source: *const core::ffi::c_void,
        size: size_t,
    ) -> *mut core::ffi::c_void;
    fn memmove(
        destination: *mut core::ffi::c_void,
        source: *const core::ffi::c_void,
        size: size_t,
    ) -> *mut core::ffi::c_void;
    fn memset(
        destination: *mut core::ffi::c_void,
        value: core::ffi::c_int,
        size: size_t,
    ) -> *mut core::ffi::c_void;
    fn memcmp(
        left: *const core::ffi::c_void,
        right: *const core::ffi::c_void,
        size: size_t,
    ) -> core::ffi::c_int;
}
