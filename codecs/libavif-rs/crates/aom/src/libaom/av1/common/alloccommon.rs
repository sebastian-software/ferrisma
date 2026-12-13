/*
 *
 * Copyright (c) 2016, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Mechanically translated from upstream/aom/av1/common/alloccommon.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.
extern "C-unwind" {
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_memalign")]
    fn aom_memalign(align: size_t, size: size_t) -> *mut core::ffi::c_void;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_malloc")]
    fn aom_malloc(size: size_t) -> *mut core::ffi::c_void;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_calloc")]
    fn aom_calloc(num: size_t, size: size_t) -> *mut core::ffi::c_void;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_free")]
    fn aom_free(memblk: *mut core::ffi::c_void);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_free_frame_buffer")]
    fn aom_free_frame_buffer(ybf: *mut YV12_BUFFER_CONFIG) -> core::ffi::c_int;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_av1_free_restoration_struct")]
    fn av1_free_restoration_struct(rst_info: *mut RestorationInfo);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_internal_error")]
    fn aom_internal_error(
        info: *mut aom_internal_error_info,
        error: aom_codec_err_t,
        fmt: *const core::ffi::c_char,
        ...
    );
}
pub type size_t = usize;
pub type int8_t = i8;
pub type int16_t = i16;
pub type int32_t = i32;
pub type int64_t = i64;
pub type uint8_t = u8;
pub type uint16_t = u16;
pub type uint32_t = u32;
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
pub type aom_bit_depth_t = aom_bit_depth;
pub type aom_bit_depth = core::ffi::c_uint;
pub const AOM_BITS_12: aom_bit_depth = 12;
pub const AOM_BITS_10: aom_bit_depth = 10;
pub const AOM_BITS_8: aom_bit_depth = 8;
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
    pub c2rust_unnamed: C2RustUnnamed_9,
    pub c2rust_unnamed_0: C2RustUnnamed_7,
    pub c2rust_unnamed_1: C2RustUnnamed_5,
    pub c2rust_unnamed_2: C2RustUnnamed_3,
    pub c2rust_unnamed_3: C2RustUnnamed_1,
    pub c2rust_unnamed_4: C2RustUnnamed,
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
pub union C2RustUnnamed {
    pub c2rust_unnamed: C2RustUnnamed_0,
    pub buffers: [*mut uint8_t; 3],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_0 {
    pub y_buffer: *mut uint8_t,
    pub u_buffer: *mut uint8_t,
    pub v_buffer: *mut uint8_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub union C2RustUnnamed_1 {
    pub c2rust_unnamed: C2RustUnnamed_2,
    pub strides: [core::ffi::c_int; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_2 {
    pub y_stride: core::ffi::c_int,
    pub uv_stride: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub union C2RustUnnamed_3 {
    pub c2rust_unnamed: C2RustUnnamed_4,
    pub crop_heights: [core::ffi::c_int; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_4 {
    pub y_crop_height: core::ffi::c_int,
    pub uv_crop_height: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub union C2RustUnnamed_5 {
    pub c2rust_unnamed: C2RustUnnamed_6,
    pub crop_widths: [core::ffi::c_int; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_6 {
    pub y_crop_width: core::ffi::c_int,
    pub uv_crop_width: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub union C2RustUnnamed_7 {
    pub c2rust_unnamed: C2RustUnnamed_8,
    pub heights: [core::ffi::c_int; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_8 {
    pub y_height: core::ffi::c_int,
    pub uv_height: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub union C2RustUnnamed_9 {
    pub c2rust_unnamed: C2RustUnnamed_10,
    pub widths: [core::ffi::c_int; 2],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct C2RustUnnamed_10 {
    pub y_width: core::ffi::c_int,
    pub uv_width: core::ffi::c_int,
}
pub type YV12_BUFFER_CONFIG = yv12_buffer_config;
pub type pthread_cond_t = libc::pthread_cond_t;
pub type pthread_mutexattr_t = libc::pthread_mutexattr_t;
pub type pthread_condattr_t = libc::pthread_condattr_t;
pub type qm_val_t = uint8_t;
pub type TX_SIZE = uint8_t;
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
pub type PLANE_TYPE = uint8_t;
pub type PREDICTION_MODE = uint8_t;
pub type UV_PREDICTION_MODE = uint8_t;
pub type MOTION_MODE = uint8_t;
pub type INTERINTRA_MODE = uint8_t;
pub type COMPOUND_TYPE = uint8_t;
pub type FILTER_INTRA_MODE = uint8_t;
pub type AV1_LEVEL = uint8_t;
pub type TXFM_CONTEXT = uint8_t;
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
pub type aom_cdf_prob = uint16_t;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct segmentation_probs {
    pub pred_cdf: [[aom_cdf_prob; 3]; 3],
    pub spatial_pred_seg_cdf: [[aom_cdf_prob; 9]; 3],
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
pub type MACROBLOCKD = macroblockd;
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
pub type AV1_COMMON = AV1Common;
pub type AV1CdefSync = AV1CdefSyncData;
pub type AV1CdefWorkerData = AV1CdefWorker;
pub const NULL: *mut core::ffi::c_void = 0 as *mut core::ffi::c_void;
pub const AOM_PLANE_Y: core::ffi::c_int = 0 as core::ffi::c_int;
pub const MAX_SB_SIZE_LOG2: core::ffi::c_int = 7 as core::ffi::c_int;
pub const MI_SIZE_LOG2: core::ffi::c_int = 2 as core::ffi::c_int;
pub const MI_SIZE_64X64: core::ffi::c_int = 64 as core::ffi::c_int >> MI_SIZE_LOG2;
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
pub const MAX_MB_PLANE: core::ffi::c_int = 3 as core::ffi::c_int;
pub const RESTORATION_UNIT_OFFSET: core::ffi::c_int = 8 as core::ffi::c_int;
pub const RESTORATION_CTX_VERT: core::ffi::c_int = 2 as core::ffi::c_int;
pub const RESTORATION_EXTRA_HORZ: core::ffi::c_int = 4 as core::ffi::c_int;
#[inline]
unsafe extern "C-unwind" fn av1_num_planes(mut cm: *const AV1_COMMON) -> core::ffi::c_int {
    return if (*(*cm).seq_params).monochrome as core::ffi::c_int != 0 {
        1 as core::ffi::c_int
    } else {
        MAX_MB_PLANE
    };
}
#[inline]
unsafe extern "C-unwind" fn calc_mi_size(mut len: core::ffi::c_int) -> core::ffi::c_int {
    return len
        + (((1 as core::ffi::c_int) << 7 as core::ffi::c_int - 2 as core::ffi::c_int)
            - 1 as core::ffi::c_int)
        & !(((1 as core::ffi::c_int) << 7 as core::ffi::c_int - 2 as core::ffi::c_int)
            - 1 as core::ffi::c_int);
}
pub const CDEF_BLOCKSIZE: core::ffi::c_int = 64 as core::ffi::c_int;
pub const CDEF_VBORDER: core::ffi::c_int = 2 as core::ffi::c_int;
pub const CDEF_HBORDER: core::ffi::c_int = 8 as core::ffi::c_int;
pub const CDEF_BSTRIDE: core::ffi::c_int = ((1 as core::ffi::c_int)
    << 7 as core::ffi::c_int) + 2 as core::ffi::c_int * 8 as core::ffi::c_int
    + (((1 as core::ffi::c_int) << 3 as core::ffi::c_int) - 1 as core::ffi::c_int)
    & !(((1 as core::ffi::c_int) << 3 as core::ffi::c_int) - 1 as core::ffi::c_int);
pub const CDEF_INBUF_SIZE: core::ffi::c_int = CDEF_BSTRIDE
    * (((1 as core::ffi::c_int) << MAX_SB_SIZE_LOG2)
        + 2 as core::ffi::c_int * CDEF_VBORDER);
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_get_MBs")]
pub unsafe extern "C-unwind" fn av1_get_MBs(
    mut width: core::ffi::c_int,
    mut height: core::ffi::c_int,
) -> core::ffi::c_int {
    let aligned_width: core::ffi::c_int = width
        + (((1 as core::ffi::c_int) << 3 as core::ffi::c_int) - 1 as core::ffi::c_int)
        & !(((1 as core::ffi::c_int) << 3 as core::ffi::c_int) - 1 as core::ffi::c_int);
    let aligned_height: core::ffi::c_int = height
        + (((1 as core::ffi::c_int) << 3 as core::ffi::c_int) - 1 as core::ffi::c_int)
        & !(((1 as core::ffi::c_int) << 3 as core::ffi::c_int) - 1 as core::ffi::c_int);
    let mi_cols: core::ffi::c_int = aligned_width >> MI_SIZE_LOG2;
    let mi_rows: core::ffi::c_int = aligned_height >> MI_SIZE_LOG2;
    let mb_cols: core::ffi::c_int = mi_cols
        + ((1 as core::ffi::c_int) << 2 as core::ffi::c_int >> 1 as core::ffi::c_int)
        >> 2 as core::ffi::c_int;
    let mb_rows: core::ffi::c_int = mi_rows
        + ((1 as core::ffi::c_int) << 2 as core::ffi::c_int >> 1 as core::ffi::c_int)
        >> 2 as core::ffi::c_int;
    return mb_rows * mb_cols;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_free_ref_frame_buffers")]
pub unsafe extern "C-unwind" fn av1_free_ref_frame_buffers(mut pool: *mut BufferPool) {
    let mut i: core::ffi::c_int = 0;
    i = 0 as core::ffi::c_int;
    while i < (*pool).num_frame_bufs as core::ffi::c_int {
        if (*((*pool).frame_bufs).offset(i as isize)).ref_count > 0 as core::ffi::c_int
            && !((*((*pool).frame_bufs).offset(i as isize)).raw_frame_buffer.data)
                .is_null()
        {
            ((*pool).release_fb_cb)
                .expect(
                    "non-null function pointer",
                )(
                (*pool).cb_priv,
                &raw mut (*((*pool).frame_bufs).offset(i as isize)).raw_frame_buffer,
            );
            let fresh6 = &raw mut (*((*pool).frame_bufs).offset(i as isize))
                .raw_frame_buffer
                .data;
            *fresh6 = 0 as *mut uint8_t;
            (*((*pool).frame_bufs).offset(i as isize)).raw_frame_buffer.size = 0
                as size_t;
            let fresh7 = &raw mut (*((*pool).frame_bufs).offset(i as isize))
                .raw_frame_buffer
                .priv_0;
            *fresh7 = NULL;
            (*((*pool).frame_bufs).offset(i as isize)).ref_count = 0 as core::ffi::c_int;
        }
        aom_free(
            (*((*pool).frame_bufs).offset(i as isize)).mvs as *mut core::ffi::c_void,
        );
        let fresh8 = &raw mut (*((*pool).frame_bufs).offset(i as isize)).mvs;
        *fresh8 = 0 as *mut MV_REF;
        aom_free(
            (*((*pool).frame_bufs).offset(i as isize)).seg_map as *mut core::ffi::c_void,
        );
        let fresh9 = &raw mut (*((*pool).frame_bufs).offset(i as isize)).seg_map;
        *fresh9 = 0 as *mut uint8_t;
        aom_free_frame_buffer(&raw mut (*((*pool).frame_bufs).offset(i as isize)).buf);
        i += 1;
    }
    aom_free((*pool).frame_bufs as *mut core::ffi::c_void);
    (*pool).frame_bufs = 0 as *mut RefCntBuffer;
    (*pool).num_frame_bufs = 0 as uint8_t;
}
#[inline]
unsafe extern "C-unwind" fn free_cdef_linebuf_conditional(
    cm: *mut AV1_COMMON,
    mut new_linebuf_size: *const size_t,
) {
    let mut cdef_info: *mut CdefInfo = &raw mut (*cm).cdef_info;
    let mut plane: core::ffi::c_int = 0 as core::ffi::c_int;
    while plane < MAX_MB_PLANE {
        if *new_linebuf_size.offset(plane as isize)
            != (*cdef_info).allocated_linebuf_size[plane as usize]
        {
            aom_free((*cdef_info).linebuf[plane as usize] as *mut core::ffi::c_void);
            (*cdef_info).linebuf[plane as usize] = 0 as *mut uint16_t;
        }
        plane += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn free_cdef_bufs_conditional(
    cm: *mut AV1_COMMON,
    mut colbuf: *mut *mut uint16_t,
    mut srcbuf: *mut *mut uint16_t,
    mut new_colbuf_size: *const size_t,
    new_srcbuf_size: size_t,
) {
    let mut cdef_info: *mut CdefInfo = &raw mut (*cm).cdef_info;
    if new_srcbuf_size != (*cdef_info).allocated_srcbuf_size {
        aom_free(*srcbuf as *mut core::ffi::c_void);
        *srcbuf = 0 as *mut uint16_t;
    }
    let mut plane: core::ffi::c_int = 0 as core::ffi::c_int;
    while plane < MAX_MB_PLANE {
        if *new_colbuf_size.offset(plane as isize)
            != (*cdef_info).allocated_colbuf_size[plane as usize]
        {
            aom_free(*colbuf.offset(plane as isize) as *mut core::ffi::c_void);
            let fresh14 = &raw mut *colbuf.offset(plane as isize);
            *fresh14 = 0 as *mut uint16_t;
        }
        plane += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn free_cdef_bufs(
    mut colbuf: *mut *mut uint16_t,
    mut srcbuf: *mut *mut uint16_t,
) {
    aom_free(*srcbuf as *mut core::ffi::c_void);
    *srcbuf = 0 as *mut uint16_t;
    let mut plane: core::ffi::c_int = 0 as core::ffi::c_int;
    while plane < MAX_MB_PLANE {
        aom_free(*colbuf.offset(plane as isize) as *mut core::ffi::c_void);
        let fresh15 = &raw mut *colbuf.offset(plane as isize);
        *fresh15 = 0 as *mut uint16_t;
        plane += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn free_cdef_row_sync(
    mut cdef_row_mt: *mut *mut AV1CdefRowSync,
    num_mi_rows: core::ffi::c_int,
) {
    if (*cdef_row_mt).is_null() {
        return;
    }
    let mut row_idx: core::ffi::c_int = 0 as core::ffi::c_int;
    while row_idx < num_mi_rows {
        if !((*(*cdef_row_mt).offset(row_idx as isize)).row_mutex_).is_null() {
            pthread_mutex_destroy((*(*cdef_row_mt).offset(row_idx as isize)).row_mutex_);
            aom_free(
                (*(*cdef_row_mt).offset(row_idx as isize)).row_mutex_
                    as *mut core::ffi::c_void,
            );
        }
        if !((*(*cdef_row_mt).offset(row_idx as isize)).row_cond_).is_null() {
            pthread_cond_destroy((*(*cdef_row_mt).offset(row_idx as isize)).row_cond_);
            aom_free(
                (*(*cdef_row_mt).offset(row_idx as isize)).row_cond_
                    as *mut core::ffi::c_void,
            );
        }
        row_idx += 1;
    }
    aom_free(*cdef_row_mt as *mut core::ffi::c_void);
    *cdef_row_mt = 0 as *mut AV1CdefRowSync;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_free_cdef_buffers")]
pub unsafe extern "C-unwind" fn av1_free_cdef_buffers(
    cm: *mut AV1_COMMON,
    mut cdef_worker: *mut *mut AV1CdefWorkerData,
    mut cdef_sync: *mut AV1CdefSync,
) {
    let mut cdef_info: *mut CdefInfo = &raw mut (*cm).cdef_info;
    let num_mi_rows: core::ffi::c_int = (*cdef_info).allocated_mi_rows;
    let mut plane: core::ffi::c_int = 0 as core::ffi::c_int;
    while plane < MAX_MB_PLANE {
        aom_free((*cdef_info).linebuf[plane as usize] as *mut core::ffi::c_void);
        (*cdef_info).linebuf[plane as usize] = 0 as *mut uint16_t;
        plane += 1;
    }
    free_cdef_bufs(((*cdef_info).colbuf).as_mut_ptr(), &raw mut (*cdef_info).srcbuf);
    free_cdef_row_sync(&raw mut (*cdef_sync).cdef_row_mt, num_mi_rows);
    if (*cdef_info).allocated_num_workers < 2 as core::ffi::c_int {
        return;
    }
    if !(*cdef_worker).is_null() {
        let mut idx: core::ffi::c_int = (*cdef_info).allocated_num_workers
            - 1 as core::ffi::c_int;
        while idx >= 1 as core::ffi::c_int {
            free_cdef_bufs(
                ((*(*cdef_worker).offset(idx as isize)).colbuf).as_mut_ptr(),
                &raw mut (*(*cdef_worker).offset(idx as isize)).srcbuf,
            );
            idx -= 1;
        }
        aom_free(*cdef_worker as *mut core::ffi::c_void);
        *cdef_worker = 0 as *mut AV1CdefWorkerData;
    }
}
#[inline]
unsafe extern "C-unwind" fn alloc_cdef_linebuf(
    cm: *mut AV1_COMMON,
    mut linebuf: *mut *mut uint16_t,
    num_planes: core::ffi::c_int,
) {
    let mut cdef_info: *mut CdefInfo = &raw mut (*cm).cdef_info;
    let mut plane: core::ffi::c_int = 0 as core::ffi::c_int;
    while plane < num_planes {
        if (*linebuf.offset(plane as isize)).is_null() {
            if cfg!(debug_assertions) as core::ffi::c_int != 0
                && (*(*cm).error).setjmp == 0
            {
                crate::platform::ferrisma_assert_fail(
                    b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                        as *const core::ffi::c_char,
                    154 as core::ffi::c_uint,
                    (::core::mem::transmute::<
                        [u8; 19],
                        [core::ffi::c_char; 19],
                    >(*b"alloc_cdef_linebuf\0"))
                        .as_ptr(),
                );
            } else {};
            let fresh13 = &raw mut *linebuf.offset(plane as isize);
            *fresh13 = aom_malloc((*cdef_info).allocated_linebuf_size[plane as usize])
                as *mut uint16_t;
            if (*linebuf.offset(plane as isize)).is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate linebuf[plane] at %s:%d\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                            as *const core::ffi::c_char,
                        154 as core::ffi::c_int,
                    );
                } else {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate linebuf[plane]\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
            }
        }
        plane += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn alloc_cdef_bufs(
    cm: *mut AV1_COMMON,
    mut colbuf: *mut *mut uint16_t,
    mut srcbuf: *mut *mut uint16_t,
    num_planes: core::ffi::c_int,
) {
    let mut cdef_info: *mut CdefInfo = &raw mut (*cm).cdef_info;
    if (*srcbuf).is_null() {
        if cfg!(debug_assertions) as core::ffi::c_int != 0
            && (*(*cm).error).setjmp == 0
        {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                    as *const core::ffi::c_char,
                163 as core::ffi::c_uint,
                (::core::mem::transmute::<
                    [u8; 16],
                    [core::ffi::c_char; 16],
                >(*b"alloc_cdef_bufs\0"))
                    .as_ptr(),
            );
        } else {};
        *srcbuf = aom_memalign(16 as size_t, (*cdef_info).allocated_srcbuf_size)
            as *mut uint16_t;
        if (*srcbuf).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate *srcbuf at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                        as *const core::ffi::c_char,
                    163 as core::ffi::c_int,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate *srcbuf\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
    }
    let mut plane: core::ffi::c_int = 0 as core::ffi::c_int;
    while plane < num_planes {
        if (*colbuf.offset(plane as isize)).is_null() {
            if cfg!(debug_assertions) as core::ffi::c_int != 0
                && (*(*cm).error).setjmp == 0
            {
                crate::platform::ferrisma_assert_fail(
                    b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                        as *const core::ffi::c_char,
                    168 as core::ffi::c_uint,
                    (::core::mem::transmute::<
                        [u8; 16],
                        [core::ffi::c_char; 16],
                    >(*b"alloc_cdef_bufs\0"))
                        .as_ptr(),
                );
            } else {};
            let fresh12 = &raw mut *colbuf.offset(plane as isize);
            *fresh12 = aom_malloc((*cdef_info).allocated_colbuf_size[plane as usize])
                as *mut uint16_t;
            if (*colbuf.offset(plane as isize)).is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate colbuf[plane] at %s:%d\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                            as *const core::ffi::c_char,
                        168 as core::ffi::c_int,
                    );
                } else {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate colbuf[plane]\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
            }
        }
        plane += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn alloc_cdef_row_sync(
    cm: *mut AV1_COMMON,
    mut cdef_row_mt: *mut *mut AV1CdefRowSync,
    num_mi_rows: core::ffi::c_int,
) {
    if !(*cdef_row_mt).is_null() {
        return;
    }
    if cfg!(debug_assertions) as core::ffi::c_int != 0 && (*(*cm).error).setjmp == 0
    {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                as *const core::ffi::c_char,
            178 as core::ffi::c_uint,
            (::core::mem::transmute::<
                [u8; 20],
                [core::ffi::c_char; 20],
            >(*b"alloc_cdef_row_sync\0"))
                .as_ptr(),
        );
    } else {};
    *cdef_row_mt = aom_calloc(
        num_mi_rows as size_t,
        ::core::mem::size_of::<AV1CdefRowSync>() as size_t,
    ) as *mut AV1CdefRowSync;
    if (*cdef_row_mt).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate *cdef_row_mt at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                    as *const core::ffi::c_char,
                178 as core::ffi::c_int,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate *cdef_row_mt\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    let mut row_idx: core::ffi::c_int = 0 as core::ffi::c_int;
    while row_idx < num_mi_rows {
        if cfg!(debug_assertions) as core::ffi::c_int != 0
            && (*(*cm).error).setjmp == 0
        {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                    as *const core::ffi::c_char,
                182 as core::ffi::c_uint,
                (::core::mem::transmute::<
                    [u8; 20],
                    [core::ffi::c_char; 20],
                >(*b"alloc_cdef_row_sync\0"))
                    .as_ptr(),
            );
        } else {};
        let fresh10 = &raw mut (*(*cdef_row_mt).offset(row_idx as isize)).row_mutex_;
        *fresh10 = aom_malloc(::core::mem::size_of::<pthread_mutex_t>() as size_t)
            as *mut pthread_mutex_t;
        if ((*(*cdef_row_mt).offset(row_idx as isize)).row_mutex_).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate (*cdef_row_mt)[row_idx].row_mutex_ at %s:%d\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                        as *const core::ffi::c_char,
                    182 as core::ffi::c_int,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate (*cdef_row_mt)[row_idx].row_mutex_\0"
                        as *const u8 as *const core::ffi::c_char,
                );
            }
        }
        pthread_mutex_init(
            (*(*cdef_row_mt).offset(row_idx as isize)).row_mutex_,
            0 as *const pthread_mutexattr_t,
        );
        if cfg!(debug_assertions) as core::ffi::c_int != 0
            && (*(*cm).error).setjmp == 0
        {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                    as *const core::ffi::c_char,
                186 as core::ffi::c_uint,
                (::core::mem::transmute::<
                    [u8; 20],
                    [core::ffi::c_char; 20],
                >(*b"alloc_cdef_row_sync\0"))
                    .as_ptr(),
            );
        } else {};
        let fresh11 = &raw mut (*(*cdef_row_mt).offset(row_idx as isize)).row_cond_;
        *fresh11 = aom_malloc(::core::mem::size_of::<pthread_cond_t>() as size_t)
            as *mut pthread_cond_t;
        if ((*(*cdef_row_mt).offset(row_idx as isize)).row_cond_).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate (*cdef_row_mt)[row_idx].row_cond_ at %s:%d\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                        as *const core::ffi::c_char,
                    186 as core::ffi::c_int,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate (*cdef_row_mt)[row_idx].row_cond_\0"
                        as *const u8 as *const core::ffi::c_char,
                );
            }
        }
        pthread_cond_init(
            (*(*cdef_row_mt).offset(row_idx as isize)).row_cond_,
            0 as *const pthread_condattr_t,
        );
        row_idx += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_alloc_cdef_buffers")]
pub unsafe extern "C-unwind" fn av1_alloc_cdef_buffers(
    cm: *mut AV1_COMMON,
    mut cdef_worker: *mut *mut AV1CdefWorkerData,
    mut cdef_sync: *mut AV1CdefSync,
    mut num_workers: core::ffi::c_int,
    mut init_worker: core::ffi::c_int,
) {
    let num_planes: core::ffi::c_int = av1_num_planes(cm) as core::ffi::c_int;
    let mut new_linebuf_size: [size_t; 3] = [0 as core::ffi::c_int as size_t, 0, 0];
    let mut new_colbuf_size: [size_t; 3] = [0 as core::ffi::c_int as size_t, 0, 0];
    let mut new_srcbuf_size: size_t = 0 as size_t;
    let cdef_info: *mut CdefInfo = &raw mut (*cm).cdef_info;
    let num_mi_rows: core::ffi::c_int = ((*cm).mi_params.mi_rows + MI_SIZE_64X64
        - 1 as core::ffi::c_int) / MI_SIZE_64X64;
    let is_num_workers_changed: core::ffi::c_int = ((*cdef_info).allocated_num_workers
        != num_workers) as core::ffi::c_int;
    let is_cdef_enabled: core::ffi::c_int = ((*(*cm).seq_params).enable_cdef
        as core::ffi::c_int != 0 && (*cm).tiles.single_tile_decoding == 0)
        as core::ffi::c_int;
    let mut num_bufs: core::ffi::c_int = 3 as core::ffi::c_int;
    if num_workers > 1 as core::ffi::c_int {
        num_bufs = ((*cm).mi_params.mi_rows + MI_SIZE_64X64 - 1 as core::ffi::c_int)
            / MI_SIZE_64X64;
    }
    if is_cdef_enabled != 0 {
        new_srcbuf_size = (::core::mem::size_of::<uint16_t>() as usize)
            .wrapping_mul(CDEF_INBUF_SIZE as usize) as size_t;
        let mut plane: core::ffi::c_int = 0 as core::ffi::c_int;
        while plane < num_planes {
            let shift: core::ffi::c_int = if plane == AOM_PLANE_Y {
                0 as core::ffi::c_int
            } else {
                (*(*cm).seq_params).subsampling_x
            };
            let luma_stride: core::ffi::c_int = ((*cm).mi_params.mi_cols
                << 2 as core::ffi::c_int)
                + (((1 as core::ffi::c_int) << 4 as core::ffi::c_int)
                    - 1 as core::ffi::c_int)
                & !(((1 as core::ffi::c_int) << 4 as core::ffi::c_int)
                    - 1 as core::ffi::c_int);
            new_linebuf_size[plane as usize] = (::core::mem::size_of::<*mut uint16_t>()
                as usize)
                .wrapping_mul(num_bufs as usize)
                .wrapping_mul((CDEF_VBORDER << 1 as core::ffi::c_int) as usize)
                .wrapping_mul((luma_stride >> shift) as usize) as size_t;
            let block_height: core::ffi::c_int = (CDEF_BLOCKSIZE << MI_SIZE_LOG2 - shift)
                * 2 as core::ffi::c_int * CDEF_VBORDER;
            new_colbuf_size[plane as usize] = (::core::mem::size_of::<uint16_t>()
                as usize)
                .wrapping_mul(block_height as usize)
                .wrapping_mul(CDEF_HBORDER as usize) as size_t;
            plane += 1;
        }
    }
    free_cdef_linebuf_conditional(cm, new_linebuf_size.as_mut_ptr());
    free_cdef_bufs_conditional(
        cm,
        ((*cdef_info).colbuf).as_mut_ptr(),
        &raw mut (*cdef_info).srcbuf,
        new_colbuf_size.as_mut_ptr(),
        new_srcbuf_size,
    );
    if !(*cdef_worker).is_null() && init_worker != 0 {
        if is_num_workers_changed != 0 {
            let mut idx: core::ffi::c_int = (*cdef_info).allocated_num_workers
                - 1 as core::ffi::c_int;
            while idx >= 1 as core::ffi::c_int {
                free_cdef_bufs(
                    ((*(*cdef_worker).offset(idx as isize)).colbuf).as_mut_ptr(),
                    &raw mut (*(*cdef_worker).offset(idx as isize)).srcbuf,
                );
                idx -= 1;
            }
            aom_free(*cdef_worker as *mut core::ffi::c_void);
            *cdef_worker = 0 as *mut AV1CdefWorkerData;
        } else if num_workers > 1 as core::ffi::c_int {
            let mut idx_0: core::ffi::c_int = num_workers - 1 as core::ffi::c_int;
            while idx_0 >= 1 as core::ffi::c_int {
                free_cdef_bufs_conditional(
                    cm,
                    ((*(*cdef_worker).offset(idx_0 as isize)).colbuf).as_mut_ptr(),
                    &raw mut (*(*cdef_worker).offset(idx_0 as isize)).srcbuf,
                    new_colbuf_size.as_mut_ptr(),
                    new_srcbuf_size,
                );
                idx_0 -= 1;
            }
        }
    }
    if (*cdef_info).allocated_mi_rows != num_mi_rows {
        free_cdef_row_sync(
            &raw mut (*cdef_sync).cdef_row_mt,
            (*cdef_info).allocated_mi_rows,
        );
    }
    (*cdef_info).allocated_srcbuf_size = new_srcbuf_size;
    memcpy(
        ((*cdef_info).allocated_colbuf_size).as_mut_ptr() as *mut core::ffi::c_void,
        new_colbuf_size.as_mut_ptr() as *const core::ffi::c_void,
        ::core::mem::size_of::<[size_t; 3]>() as size_t,
    );
    memcpy(
        ((*cdef_info).allocated_linebuf_size).as_mut_ptr() as *mut core::ffi::c_void,
        new_linebuf_size.as_mut_ptr() as *const core::ffi::c_void,
        ::core::mem::size_of::<[size_t; 3]>() as size_t,
    );
    (*cdef_info).allocated_mi_rows = num_mi_rows;
    (*cdef_info).allocated_num_workers = num_workers;
    if is_cdef_enabled == 0 {
        return;
    }
    alloc_cdef_bufs(
        cm,
        ((*cdef_info).colbuf).as_mut_ptr(),
        &raw mut (*cdef_info).srcbuf,
        num_planes,
    );
    alloc_cdef_linebuf(cm, ((*cdef_info).linebuf).as_mut_ptr(), num_planes);
    if num_workers < 2 as core::ffi::c_int {
        return;
    }
    if init_worker != 0 {
        if (*cdef_worker).is_null() {
            if cfg!(debug_assertions) as core::ffi::c_int != 0
                && (*(*cm).error).setjmp == 0
            {
                crate::platform::ferrisma_assert_fail(
                    b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                        as *const core::ffi::c_char,
                    285 as core::ffi::c_uint,
                    (::core::mem::transmute::<
                        [u8; 23],
                        [core::ffi::c_char; 23],
                    >(*b"av1_alloc_cdef_buffers\0"))
                        .as_ptr(),
                );
            } else {};
            *cdef_worker = aom_calloc(
                num_workers as size_t,
                ::core::mem::size_of::<AV1CdefWorkerData>() as size_t,
            ) as *mut AV1CdefWorkerData;
            if (*cdef_worker).is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate *cdef_worker at %s:%d\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                            as *const core::ffi::c_char,
                        285 as core::ffi::c_int,
                    );
                } else {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate *cdef_worker\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
            }
        }
        let mut idx_1: core::ffi::c_int = num_workers - 1 as core::ffi::c_int;
        while idx_1 >= 1 as core::ffi::c_int {
            alloc_cdef_bufs(
                cm,
                ((*(*cdef_worker).offset(idx_1 as isize)).colbuf).as_mut_ptr(),
                &raw mut (*(*cdef_worker).offset(idx_1 as isize)).srcbuf,
                num_planes,
            );
            idx_1 -= 1;
        }
    }
    alloc_cdef_row_sync(
        cm,
        &raw mut (*cdef_sync).cdef_row_mt,
        (*cdef_info).allocated_mi_rows,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_alloc_restoration_buffers")]
pub unsafe extern "C-unwind" fn av1_alloc_restoration_buffers(
    mut cm: *mut AV1_COMMON,
    mut is_sgr_enabled: bool,
) {
    let num_planes: core::ffi::c_int = av1_num_planes(cm) as core::ffi::c_int;
    if ((*cm).rst_tmpbuf).is_null() && is_sgr_enabled as core::ffi::c_int != 0 {
        if cfg!(debug_assertions) as core::ffi::c_int != 0
            && (*(*cm).error).setjmp == 0
        {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                    as *const core::ffi::c_char,
                304 as core::ffi::c_uint,
                (::core::mem::transmute::<
                    [u8; 30],
                    [core::ffi::c_char; 30],
                >(*b"av1_alloc_restoration_buffers\0"))
                    .as_ptr(),
            );
        } else {};
        (*cm).rst_tmpbuf = aom_memalign(
            16 as size_t,
            (((256 as core::ffi::c_int * 3 as core::ffi::c_int / 2 as core::ffi::c_int
                + 2 as core::ffi::c_int * 3 as core::ffi::c_int + 16 as core::ffi::c_int)
                * (256 as core::ffi::c_int * 3 as core::ffi::c_int
                    / 2 as core::ffi::c_int
                    + 2 as core::ffi::c_int * 3 as core::ffi::c_int
                    + 8 as core::ffi::c_int) * 2 as core::ffi::c_int) as size_t)
                .wrapping_mul(::core::mem::size_of::<int32_t>() as size_t),
        ) as *mut int32_t;
        if ((*cm).rst_tmpbuf).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cm->rst_tmpbuf at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                        as *const core::ffi::c_char,
                    304 as core::ffi::c_int,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cm->rst_tmpbuf\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
    }
    if ((*cm).rlbs).is_null() {
        if cfg!(debug_assertions) as core::ffi::c_int != 0
            && (*(*cm).error).setjmp == 0
        {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                    as *const core::ffi::c_char,
                308 as core::ffi::c_uint,
                (::core::mem::transmute::<
                    [u8; 30],
                    [core::ffi::c_char; 30],
                >(*b"av1_alloc_restoration_buffers\0"))
                    .as_ptr(),
            );
        } else {};
        (*cm).rlbs = aom_malloc(
            ::core::mem::size_of::<RestorationLineBuffers>() as size_t,
        ) as *mut RestorationLineBuffers;
        if ((*cm).rlbs).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cm->rlbs at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                        as *const core::ffi::c_char,
                    308 as core::ffi::c_int,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cm->rlbs\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
    }
    let mut mi_h: core::ffi::c_int = (*cm).mi_params.mi_rows;
    let ext_h: core::ffi::c_int = RESTORATION_UNIT_OFFSET + (mi_h << MI_SIZE_LOG2);
    let num_stripes: core::ffi::c_int = (ext_h + 63 as core::ffi::c_int)
        / 64 as core::ffi::c_int;
    let frame_w: core::ffi::c_int = (*cm).superres_upscaled_width;
    let use_highbd: core::ffi::c_int = (*(*cm).seq_params).use_highbitdepth
        as core::ffi::c_int;
    let mut p: core::ffi::c_int = 0 as core::ffi::c_int;
    while p < num_planes {
        let is_uv: core::ffi::c_int = (p > 0 as core::ffi::c_int) as core::ffi::c_int;
        let ss_x: core::ffi::c_int = (is_uv != 0
            && (*(*cm).seq_params).subsampling_x != 0) as core::ffi::c_int;
        let plane_w: core::ffi::c_int = (frame_w + ss_x >> ss_x)
            + 2 as core::ffi::c_int * RESTORATION_EXTRA_HORZ;
        let stride: core::ffi::c_int = plane_w
            + (((1 as core::ffi::c_int) << 5 as core::ffi::c_int)
                - 1 as core::ffi::c_int)
            & !(((1 as core::ffi::c_int) << 5 as core::ffi::c_int)
                - 1 as core::ffi::c_int);
        let buf_size: core::ffi::c_int = num_stripes * stride * RESTORATION_CTX_VERT
            << use_highbd;
        let mut boundaries: *mut RestorationStripeBoundaries = &raw mut (*((*cm).rst_info)
            .as_mut_ptr()
            .offset(p as isize))
            .boundaries;
        if buf_size != (*boundaries).stripe_boundary_size
            || ((*boundaries).stripe_boundary_above).is_null()
            || ((*boundaries).stripe_boundary_below).is_null()
        {
            aom_free((*boundaries).stripe_boundary_above as *mut core::ffi::c_void);
            aom_free((*boundaries).stripe_boundary_below as *mut core::ffi::c_void);
            if cfg!(debug_assertions) as core::ffi::c_int != 0
                && (*(*cm).error).setjmp == 0
            {
                crate::platform::ferrisma_assert_fail(
                    b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                        as *const core::ffi::c_char,
                    340 as core::ffi::c_uint,
                    (::core::mem::transmute::<
                        [u8; 30],
                        [core::ffi::c_char; 30],
                    >(*b"av1_alloc_restoration_buffers\0"))
                        .as_ptr(),
                );
            } else {};
            (*boundaries).stripe_boundary_above = aom_memalign(
                32 as size_t,
                buf_size as size_t,
            ) as *mut uint8_t;
            if ((*boundaries).stripe_boundary_above).is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate boundaries->stripe_boundary_above at %s:%d\0"
                            as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                            as *const core::ffi::c_char,
                        340 as core::ffi::c_int,
                    );
                } else {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate boundaries->stripe_boundary_above\0"
                            as *const u8 as *const core::ffi::c_char,
                    );
                }
            }
            if cfg!(debug_assertions) as core::ffi::c_int != 0
                && (*(*cm).error).setjmp == 0
            {
                crate::platform::ferrisma_assert_fail(
                    b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                        as *const core::ffi::c_char,
                    342 as core::ffi::c_uint,
                    (::core::mem::transmute::<
                        [u8; 30],
                        [core::ffi::c_char; 30],
                    >(*b"av1_alloc_restoration_buffers\0"))
                        .as_ptr(),
                );
            } else {};
            (*boundaries).stripe_boundary_below = aom_memalign(
                32 as size_t,
                buf_size as size_t,
            ) as *mut uint8_t;
            if ((*boundaries).stripe_boundary_below).is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate boundaries->stripe_boundary_below at %s:%d\0"
                            as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                            as *const core::ffi::c_char,
                        342 as core::ffi::c_int,
                    );
                } else {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate boundaries->stripe_boundary_below\0"
                            as *const u8 as *const core::ffi::c_char,
                    );
                }
            }
            (*boundaries).stripe_boundary_size = buf_size;
        }
        (*boundaries).stripe_boundary_stride = stride;
        p += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_free_restoration_buffers")]
pub unsafe extern "C-unwind" fn av1_free_restoration_buffers(mut cm: *mut AV1_COMMON) {
    let mut p: core::ffi::c_int = 0;
    p = 0 as core::ffi::c_int;
    while p < MAX_MB_PLANE {
        av1_free_restoration_struct(
            &raw mut *((*cm).rst_info).as_mut_ptr().offset(p as isize),
        );
        p += 1;
    }
    aom_free((*cm).rst_tmpbuf as *mut core::ffi::c_void);
    (*cm).rst_tmpbuf = 0 as *mut int32_t;
    aom_free((*cm).rlbs as *mut core::ffi::c_void);
    (*cm).rlbs = 0 as *mut RestorationLineBuffers;
    p = 0 as core::ffi::c_int;
    while p < MAX_MB_PLANE {
        let mut boundaries: *mut RestorationStripeBoundaries = &raw mut (*((*cm).rst_info)
            .as_mut_ptr()
            .offset(p as isize))
            .boundaries;
        aom_free((*boundaries).stripe_boundary_above as *mut core::ffi::c_void);
        aom_free((*boundaries).stripe_boundary_below as *mut core::ffi::c_void);
        (*boundaries).stripe_boundary_above = 0 as *mut uint8_t;
        (*boundaries).stripe_boundary_below = 0 as *mut uint8_t;
        p += 1;
    }
    aom_free_frame_buffer(&raw mut (*cm).rst_frame);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_free_above_context_buffers")]
pub unsafe extern "C-unwind" fn av1_free_above_context_buffers(
    mut above_contexts: *mut CommonContexts,
) {
    let mut i: core::ffi::c_int = 0;
    let num_planes: core::ffi::c_int = (*above_contexts).num_planes;
    let mut tile_row: core::ffi::c_int = 0 as core::ffi::c_int;
    while tile_row < (*above_contexts).num_tile_rows {
        i = 0 as core::ffi::c_int;
        while i < num_planes {
            if ((*above_contexts).entropy[i as usize]).is_null() {
                break;
            }
            aom_free(
                *((*above_contexts).entropy[i as usize]).offset(tile_row as isize)
                    as *mut core::ffi::c_void,
            );
            let fresh0 = &raw mut *((*above_contexts).entropy[i as usize])
                .offset(tile_row as isize);
            *fresh0 = 0 as *mut ENTROPY_CONTEXT;
            i += 1;
        }
        if !((*above_contexts).partition).is_null() {
            aom_free(
                *((*above_contexts).partition).offset(tile_row as isize)
                    as *mut core::ffi::c_void,
            );
            let fresh1 = &raw mut *((*above_contexts).partition)
                .offset(tile_row as isize);
            *fresh1 = 0 as *mut PARTITION_CONTEXT;
        }
        if !((*above_contexts).txfm).is_null() {
            aom_free(
                *((*above_contexts).txfm).offset(tile_row as isize)
                    as *mut core::ffi::c_void,
            );
            let fresh2 = &raw mut *((*above_contexts).txfm).offset(tile_row as isize);
            *fresh2 = 0 as *mut TXFM_CONTEXT;
        }
        tile_row += 1;
    }
    i = 0 as core::ffi::c_int;
    while i < num_planes {
        aom_free((*above_contexts).entropy[i as usize] as *mut core::ffi::c_void);
        (*above_contexts).entropy[i as usize] = 0 as *mut *mut ENTROPY_CONTEXT;
        i += 1;
    }
    aom_free((*above_contexts).partition as *mut core::ffi::c_void);
    (*above_contexts).partition = 0 as *mut *mut PARTITION_CONTEXT;
    aom_free((*above_contexts).txfm as *mut core::ffi::c_void);
    (*above_contexts).txfm = 0 as *mut *mut TXFM_CONTEXT;
    (*above_contexts).num_tile_rows = 0 as core::ffi::c_int;
    (*above_contexts).num_mi_cols = 0 as core::ffi::c_int;
    (*above_contexts).num_planes = 0 as core::ffi::c_int;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_free_context_buffers")]
pub unsafe extern "C-unwind" fn av1_free_context_buffers(mut cm: *mut AV1_COMMON) {
    if ((*cm).mi_params.free_mi).is_some() {
        ((*cm).mi_params.free_mi)
            .expect("non-null function pointer")(&raw mut (*cm).mi_params);
    }
    av1_free_above_context_buffers(&raw mut (*cm).above_contexts);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_alloc_above_context_buffers")]
pub unsafe extern "C-unwind" fn av1_alloc_above_context_buffers(
    mut above_contexts: *mut CommonContexts,
    mut num_tile_rows: core::ffi::c_int,
    mut num_mi_cols: core::ffi::c_int,
    mut num_planes: core::ffi::c_int,
) -> core::ffi::c_int {
    let aligned_mi_cols: core::ffi::c_int = num_mi_cols
        + (((1 as core::ffi::c_int) << 7 as core::ffi::c_int - 2 as core::ffi::c_int)
            - 1 as core::ffi::c_int)
        & !(((1 as core::ffi::c_int) << 7 as core::ffi::c_int - 2 as core::ffi::c_int)
            - 1 as core::ffi::c_int);
    (*above_contexts).num_tile_rows = num_tile_rows;
    (*above_contexts).num_mi_cols = aligned_mi_cols;
    (*above_contexts).num_planes = num_planes;
    let mut plane_idx: core::ffi::c_int = 0 as core::ffi::c_int;
    while plane_idx < num_planes {
        (*above_contexts).entropy[plane_idx as usize] = aom_calloc(
            num_tile_rows as size_t,
            ::core::mem::size_of::<*mut *mut ENTROPY_CONTEXT>() as size_t,
        ) as *mut *mut ENTROPY_CONTEXT;
        if ((*above_contexts).entropy[plane_idx as usize]).is_null() {
            return 1 as core::ffi::c_int;
        }
        plane_idx += 1;
    }
    (*above_contexts).partition = aom_calloc(
        num_tile_rows as size_t,
        ::core::mem::size_of::<*mut *mut PARTITION_CONTEXT>() as size_t,
    ) as *mut *mut PARTITION_CONTEXT;
    if ((*above_contexts).partition).is_null() {
        return 1 as core::ffi::c_int;
    }
    (*above_contexts).txfm = aom_calloc(
        num_tile_rows as size_t,
        ::core::mem::size_of::<*mut *mut TXFM_CONTEXT>() as size_t,
    ) as *mut *mut TXFM_CONTEXT;
    if ((*above_contexts).txfm).is_null() {
        return 1 as core::ffi::c_int;
    }
    let mut tile_row: core::ffi::c_int = 0 as core::ffi::c_int;
    while tile_row < num_tile_rows {
        let mut plane_idx_0: core::ffi::c_int = 0 as core::ffi::c_int;
        while plane_idx_0 < num_planes {
            let fresh3 = &raw mut *((*above_contexts).entropy[plane_idx_0 as usize])
                .offset(tile_row as isize);
            *fresh3 = aom_calloc(
                aligned_mi_cols as size_t,
                ::core::mem::size_of::<ENTROPY_CONTEXT>() as size_t,
            ) as *mut ENTROPY_CONTEXT;
            if (*((*above_contexts).entropy[plane_idx_0 as usize])
                .offset(tile_row as isize))
                .is_null()
            {
                return 1 as core::ffi::c_int;
            }
            plane_idx_0 += 1;
        }
        let fresh4 = &raw mut *((*above_contexts).partition).offset(tile_row as isize);
        *fresh4 = aom_calloc(
            aligned_mi_cols as size_t,
            ::core::mem::size_of::<PARTITION_CONTEXT>() as size_t,
        ) as *mut PARTITION_CONTEXT;
        if (*((*above_contexts).partition).offset(tile_row as isize)).is_null() {
            return 1 as core::ffi::c_int;
        }
        let fresh5 = &raw mut *((*above_contexts).txfm).offset(tile_row as isize);
        *fresh5 = aom_calloc(
            aligned_mi_cols as size_t,
            ::core::mem::size_of::<TXFM_CONTEXT>() as size_t,
        ) as *mut TXFM_CONTEXT;
        if (*((*above_contexts).txfm).offset(tile_row as isize)).is_null() {
            return 1 as core::ffi::c_int;
        }
        tile_row += 1;
    }
    return 0 as core::ffi::c_int;
}
unsafe extern "C-unwind" fn alloc_mi(
    mut mi_params: *mut CommonModeInfoParams,
) -> core::ffi::c_int {
    let aligned_mi_rows: core::ffi::c_int = calc_mi_size((*mi_params).mi_rows)
        as core::ffi::c_int;
    let mi_grid_size: core::ffi::c_int = (*mi_params).mi_stride * aligned_mi_rows;
    let alloc_size_1d: core::ffi::c_int = mi_size_wide[(*mi_params).mi_alloc_bsize
        as usize] as core::ffi::c_int;
    let alloc_mi_size: core::ffi::c_int = (*mi_params).mi_alloc_stride
        * (aligned_mi_rows / alloc_size_1d);
    if (*mi_params).mi_alloc_size < alloc_mi_size
        || (*mi_params).mi_grid_size < mi_grid_size
    {
        ((*mi_params).free_mi)
            .expect("non-null function pointer")(mi_params as *mut CommonModeInfoParams);
        (*mi_params).mi_alloc = aom_calloc(
            alloc_mi_size as size_t,
            ::core::mem::size_of::<MB_MODE_INFO>() as size_t,
        ) as *mut MB_MODE_INFO;
        if ((*mi_params).mi_alloc).is_null() {
            return 1 as core::ffi::c_int;
        }
        (*mi_params).mi_alloc_size = alloc_mi_size;
        (*mi_params).mi_grid_base = aom_calloc(
            mi_grid_size as size_t,
            ::core::mem::size_of::<*mut MB_MODE_INFO>() as size_t,
        ) as *mut *mut MB_MODE_INFO;
        if ((*mi_params).mi_grid_base).is_null() {
            return 1 as core::ffi::c_int;
        }
        (*mi_params).tx_type_map = aom_calloc(
            mi_grid_size as size_t,
            ::core::mem::size_of::<TX_TYPE>() as size_t,
        ) as *mut TX_TYPE;
        if ((*mi_params).tx_type_map).is_null() {
            return 1 as core::ffi::c_int;
        }
        (*mi_params).mi_grid_size = mi_grid_size;
    }
    return 0 as core::ffi::c_int;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_alloc_context_buffers")]
pub unsafe extern "C-unwind" fn av1_alloc_context_buffers(
    mut cm: *mut AV1_COMMON,
    mut width: core::ffi::c_int,
    mut height: core::ffi::c_int,
    mut min_partition_size: BLOCK_SIZE,
) -> core::ffi::c_int {
    let mi_params: *mut CommonModeInfoParams = &raw mut (*cm).mi_params;
    ((*mi_params).set_mb_mi)
        .expect(
            "non-null function pointer",
        )(mi_params as *mut CommonModeInfoParams, width, height, min_partition_size);
    if alloc_mi(mi_params) != 0 {
        ((*mi_params).set_mb_mi)
            .expect(
                "non-null function pointer",
            )(
            mi_params as *mut CommonModeInfoParams,
            0 as core::ffi::c_int,
            0 as core::ffi::c_int,
            BLOCK_4X4,
        );
        av1_free_context_buffers(cm);
        return 1 as core::ffi::c_int;
    } else {
        return 0 as core::ffi::c_int
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_remove_common")]
pub unsafe extern "C-unwind" fn av1_remove_common(mut cm: *mut AV1_COMMON) {
    av1_free_context_buffers(cm);
    aom_free((*cm).fc as *mut core::ffi::c_void);
    (*cm).fc = 0 as *mut FRAME_CONTEXT;
    aom_free((*cm).default_frame_context as *mut core::ffi::c_void);
    (*cm).default_frame_context = 0 as *mut FRAME_CONTEXT;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_init_mi_buffers")]
pub unsafe extern "C-unwind" fn av1_init_mi_buffers(mut mi_params: *mut CommonModeInfoParams) {
    ((*mi_params).setup_mi)
        .expect("non-null function pointer")(mi_params as *mut CommonModeInfoParams);
}

extern "C" {
    fn memcpy(
        destination: *mut core::ffi::c_void,
        source: *const core::ffi::c_void,
        size: size_t,
    ) -> *mut core::ffi::c_void;
    fn pthread_mutex_init(
        mutex: *mut pthread_mutex_t,
        attributes: *const pthread_mutexattr_t,
    ) -> core::ffi::c_int;
    fn pthread_mutex_destroy(mutex: *mut pthread_mutex_t) -> core::ffi::c_int;
    fn pthread_cond_init(
        condition: *mut pthread_cond_t,
        attributes: *const pthread_condattr_t,
    ) -> core::ffi::c_int;
    fn pthread_cond_destroy(condition: *mut pthread_cond_t) -> core::ffi::c_int;
}
