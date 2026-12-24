// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/codec_dav1d.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;
use crate::avif::avifImageFreePlanes;
use crate::mem::{avifCalloc, avifFree};
use libc::memset;

extern "C" {
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_dav1d_picture_unref")]
    fn dav1d_picture_unref(p: *mut Dav1dPicture);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_dav1d_data_wrap")]
    fn dav1d_data_wrap(
        data: *mut Dav1dData,
        buf: *const u8,
        sz: usize,
        free_callback: Option<
            unsafe extern "C" fn(*const u8, *mut core::ffi::c_void) -> (),
        >,
        cookie: *mut core::ffi::c_void,
    ) -> i32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_dav1d_data_unref")]
    fn dav1d_data_unref(data: *mut Dav1dData);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_dav1d_version")]
    fn dav1d_version() -> *const core::ffi::c_char;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_dav1d_default_settings")]
    fn dav1d_default_settings(s: *mut Dav1dSettings);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_dav1d_open")]
    fn dav1d_open(
        c_out: *mut *mut Dav1dContext,
        s: *const Dav1dSettings,
    ) -> i32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_dav1d_send_data")]
    fn dav1d_send_data(c: *mut Dav1dContext, in_0: *mut Dav1dData) -> i32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_dav1d_get_picture")]
    fn dav1d_get_picture(
        c: *mut Dav1dContext,
        out: *mut Dav1dPicture,
    ) -> i32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_dav1d_close")]
    fn dav1d_close(c_out: *mut *mut Dav1dContext);
    fn vsnprintf(
        __str: *mut core::ffi::c_char,
        __size: usize,
        __format: *const core::ffi::c_char,
        _: core::ffi::VaList,
    ) -> i32;
}
#[repr(C)]
pub struct Dav1dRef([u8; 0], core::marker::PhantomData<(*mut u8, core::marker::PhantomPinned)>);
#[repr(C)]
pub struct Dav1dContext([u8; 0], core::marker::PhantomData<(*mut u8, core::marker::PhantomPinned)>);
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifCodecInternal {
    pub dav1dContext: *mut Dav1dContext,
    pub dav1dPicture: Dav1dPicture,
    pub hasPicture: avifBool,
    pub colorRange: avifRange,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dPicture {
    pub seq_hdr: *mut Dav1dSequenceHeader,
    pub frame_hdr: *mut Dav1dFrameHeader,
    pub data: [*mut core::ffi::c_void; 3],
    pub stride: [isize; 2],
    pub p: Dav1dPictureParameters,
    pub m: Dav1dDataProps,
    pub content_light: *mut Dav1dContentLightLevel,
    pub mastering_display: *mut Dav1dMasteringDisplay,
    pub itut_t35: *mut Dav1dITUTT35,
    pub n_itut_t35: usize,
    pub reserved: [usize; 4],
    pub frame_hdr_ref: *mut Dav1dRef,
    pub seq_hdr_ref: *mut Dav1dRef,
    pub content_light_ref: *mut Dav1dRef,
    pub mastering_display_ref: *mut Dav1dRef,
    pub itut_t35_ref: *mut Dav1dRef,
    pub reserved_ref: [usize; 4],
    pub ref_0: *mut Dav1dRef,
    pub allocator_data: *mut core::ffi::c_void,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dITUTT35 {
    pub country_code: u8,
    pub country_code_extension_byte: u8,
    pub payload_size: usize,
    pub payload: *mut u8,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dMasteringDisplay {
    pub primaries: [[u16; 2]; 3],
    pub white_point: [u16; 2],
    pub max_luminance: u32,
    pub min_luminance: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dContentLightLevel {
    pub max_content_light_level: u16,
    pub max_frame_average_light_level: u16,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dDataProps {
    pub timestamp: i64,
    pub duration: i64,
    pub offset: i64,
    pub size: usize,
    pub user_data: Dav1dUserData,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dUserData {
    pub data: *const u8,
    pub ref_0: *mut Dav1dRef,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dPictureParameters {
    pub w: i32,
    pub h: i32,
    pub layout: Dav1dPixelLayout,
    pub bpc: i32,
}
pub type Dav1dPixelLayout = u32;
pub const DAV1D_PIXEL_LAYOUT_I444: Dav1dPixelLayout = 3;
pub const DAV1D_PIXEL_LAYOUT_I422: Dav1dPixelLayout = 2;
pub const DAV1D_PIXEL_LAYOUT_I420: Dav1dPixelLayout = 1;
pub const DAV1D_PIXEL_LAYOUT_I400: Dav1dPixelLayout = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dFrameHeader {
    pub film_grain: Dav1dFrameHeaderFilmGrain,
    pub frame_type: Dav1dFrameType,
    pub width: [i32; 2],
    pub height: i32,
    pub frame_offset: u8,
    pub temporal_id: u8,
    pub spatial_id: u8,
    pub show_existing_frame: u8,
    pub existing_frame_idx: u8,
    pub frame_id: u32,
    pub frame_presentation_delay: u32,
    pub show_frame: u8,
    pub showable_frame: u8,
    pub error_resilient_mode: u8,
    pub disable_cdf_update: u8,
    pub allow_screen_content_tools: u8,
    pub force_integer_mv: u8,
    pub frame_size_override: u8,
    pub primary_ref_frame: u8,
    pub buffer_removal_time_present: u8,
    pub operating_points: [Dav1dFrameHeaderOperatingPoint; 32],
    pub refresh_frame_flags: u8,
    pub render_width: i32,
    pub render_height: i32,
    pub super_res: Dav1dFrameHeaderSuperRes,
    pub have_render_size: u8,
    pub allow_intrabc: u8,
    pub frame_ref_short_signaling: u8,
    pub refidx: [i8; 7],
    pub hp: u8,
    pub subpel_filter_mode: Dav1dFilterMode,
    pub switchable_motion_mode: u8,
    pub use_ref_frame_mvs: u8,
    pub refresh_context: u8,
    pub tiling: Dav1dFrameHeaderTiling,
    pub quant: Dav1dFrameHeaderQuant,
    pub segmentation: Dav1dFrameHeaderSegmentation,
    pub delta: Dav1dFrameHeaderDelta,
    pub all_lossless: u8,
    pub loopfilter: Dav1dFrameHeaderLoopfilter,
    pub cdef: Dav1dFrameHeaderCdef,
    pub restoration: Dav1dFrameHeaderRestoration,
    pub txfm_mode: Dav1dTxfmMode,
    pub switchable_comp_refs: u8,
    pub skip_mode_allowed: u8,
    pub skip_mode_enabled: u8,
    pub skip_mode_refs: [i8; 2],
    pub warp_motion: u8,
    pub reduced_txtp_set: u8,
    pub gmv: [Dav1dWarpedMotionParams; 7],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dWarpedMotionParams {
    pub type_0: Dav1dWarpedMotionType,
    pub matrix: [i32; 6],
    pub u: Dav1dWarpedMotionParamsUnion,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub union Dav1dWarpedMotionParamsUnion {
    pub p: Dav1dWarpedMotionParamsShear,
    pub abcd: [i16; 4],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dWarpedMotionParamsShear {
    pub alpha: i16,
    pub beta: i16,
    pub gamma: i16,
    pub delta: i16,
}
pub type Dav1dWarpedMotionType = u32;
pub const DAV1D_WM_TYPE_AFFINE: Dav1dWarpedMotionType = 3;
pub const DAV1D_WM_TYPE_ROT_ZOOM: Dav1dWarpedMotionType = 2;
pub const DAV1D_WM_TYPE_TRANSLATION: Dav1dWarpedMotionType = 1;
pub const DAV1D_WM_TYPE_IDENTITY: Dav1dWarpedMotionType = 0;
pub type Dav1dTxfmMode = u32;
pub const DAV1D_N_TX_MODES: Dav1dTxfmMode = 3;
pub const DAV1D_TX_SWITCHABLE: Dav1dTxfmMode = 2;
pub const DAV1D_TX_LARGEST: Dav1dTxfmMode = 1;
pub const DAV1D_TX_4X4_ONLY: Dav1dTxfmMode = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dFrameHeaderRestoration {
    pub type_0: [Dav1dRestorationType; 3],
    pub unit_size: [u8; 2],
}
pub type Dav1dRestorationType = u32;
pub const DAV1D_RESTORATION_SGRPROJ: Dav1dRestorationType = 3;
pub const DAV1D_RESTORATION_WIENER: Dav1dRestorationType = 2;
pub const DAV1D_RESTORATION_SWITCHABLE: Dav1dRestorationType = 1;
pub const DAV1D_RESTORATION_NONE: Dav1dRestorationType = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dFrameHeaderCdef {
    pub damping: u8,
    pub n_bits: u8,
    pub y_strength: [u8; 8],
    pub uv_strength: [u8; 8],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dFrameHeaderLoopfilter {
    pub level_y: [u8; 2],
    pub level_u: u8,
    pub level_v: u8,
    pub mode_ref_delta_enabled: u8,
    pub mode_ref_delta_update: u8,
    pub mode_ref_deltas: Dav1dLoopfilterModeRefDeltas,
    pub sharpness: u8,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dLoopfilterModeRefDeltas {
    pub mode_delta: [i8; 2],
    pub ref_delta: [i8; 8],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dFrameHeaderDelta {
    pub q: Dav1dFrameHeaderDeltaQ,
    pub lf: Dav1dFrameHeaderDeltaLf,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dFrameHeaderDeltaLf {
    pub present: u8,
    pub res_log2: u8,
    pub multi: u8,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dFrameHeaderDeltaQ {
    pub present: u8,
    pub res_log2: u8,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dFrameHeaderSegmentation {
    pub enabled: u8,
    pub update_map: u8,
    pub temporal: u8,
    pub update_data: u8,
    pub seg_data: Dav1dSegmentationDataSet,
    pub lossless: [u8; 8],
    pub qidx: [u8; 8],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dSegmentationDataSet {
    pub d: [Dav1dSegmentationData; 8],
    pub preskip: u8,
    pub last_active_segid: i8,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dSegmentationData {
    pub delta_q: i16,
    pub delta_lf_y_v: i8,
    pub delta_lf_y_h: i8,
    pub delta_lf_u: i8,
    pub delta_lf_v: i8,
    pub ref_0: i8,
    pub skip: u8,
    pub globalmv: u8,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dFrameHeaderQuant {
    pub yac: u8,
    pub ydc_delta: i8,
    pub udc_delta: i8,
    pub uac_delta: i8,
    pub vdc_delta: i8,
    pub vac_delta: i8,
    pub qm: u8,
    pub qm_y: u8,
    pub qm_u: u8,
    pub qm_v: u8,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dFrameHeaderTiling {
    pub uniform: u8,
    pub n_bytes: u8,
    pub min_log2_cols: u8,
    pub max_log2_cols: u8,
    pub log2_cols: u8,
    pub cols: u8,
    pub min_log2_rows: u8,
    pub max_log2_rows: u8,
    pub log2_rows: u8,
    pub rows: u8,
    pub col_start_sb: [u16; 65],
    pub row_start_sb: [u16; 65],
    pub update: u16,
}
pub type Dav1dFilterMode = u32;
pub const DAV1D_FILTER_SWITCHABLE: Dav1dFilterMode = 4;
pub const DAV1D_N_FILTERS: Dav1dFilterMode = 4;
pub const DAV1D_FILTER_BILINEAR: Dav1dFilterMode = 3;
pub const DAV1D_N_SWITCHABLE_FILTERS: Dav1dFilterMode = 3;
pub const DAV1D_FILTER_8TAP_SHARP: Dav1dFilterMode = 2;
pub const DAV1D_FILTER_8TAP_SMOOTH: Dav1dFilterMode = 1;
pub const DAV1D_FILTER_8TAP_REGULAR: Dav1dFilterMode = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dFrameHeaderSuperRes {
    pub width_scale_denominator: u8,
    pub enabled: u8,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dFrameHeaderOperatingPoint {
    pub buffer_removal_time: u32,
}
pub type Dav1dFrameType = u32;
pub const DAV1D_FRAME_TYPE_SWITCH: Dav1dFrameType = 3;
pub const DAV1D_FRAME_TYPE_INTRA: Dav1dFrameType = 2;
pub const DAV1D_FRAME_TYPE_INTER: Dav1dFrameType = 1;
pub const DAV1D_FRAME_TYPE_KEY: Dav1dFrameType = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dFrameHeaderFilmGrain {
    pub data: Dav1dFilmGrainData,
    pub present: u8,
    pub update: u8,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dFilmGrainData {
    pub seed: u32,
    pub num_y_points: i32,
    pub y_points: [[u8; 2]; 14],
    pub chroma_scaling_from_luma: i32,
    pub num_uv_points: [i32; 2],
    pub uv_points: [[[u8; 2]; 10]; 2],
    pub scaling_shift: i32,
    pub ar_coeff_lag: i32,
    pub ar_coeffs_y: [i8; 24],
    pub ar_coeffs_uv: [[i8; 28]; 2],
    pub ar_coeff_shift: u64,
    pub grain_scale_shift: i32,
    pub uv_mult: [i32; 2],
    pub uv_luma_mult: [i32; 2],
    pub uv_offset: [i32; 2],
    pub overlap_flag: i32,
    pub clip_to_restricted_range: i32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dSequenceHeader {
    pub profile: u8,
    pub max_width: i32,
    pub max_height: i32,
    pub layout: Dav1dPixelLayout,
    pub pri: Dav1dColorPrimaries,
    pub trc: Dav1dTransferCharacteristics,
    pub mtrx: Dav1dMatrixCoefficients,
    pub chr: Dav1dChromaSamplePosition,
    pub hbd: u8,
    pub color_range: u8,
    pub num_operating_points: u8,
    pub operating_points: [Dav1dSequenceHeaderOperatingPoint; 32],
    pub still_picture: u8,
    pub reduced_still_picture_header: u8,
    pub timing_info_present: u8,
    pub num_units_in_tick: u32,
    pub time_scale: u32,
    pub equal_picture_interval: u8,
    pub num_ticks_per_picture: u32,
    pub decoder_model_info_present: u8,
    pub encoder_decoder_buffer_delay_length: u8,
    pub num_units_in_decoding_tick: u32,
    pub buffer_removal_delay_length: u8,
    pub frame_presentation_delay_length: u8,
    pub display_model_info_present: u8,
    pub width_n_bits: u8,
    pub height_n_bits: u8,
    pub frame_id_numbers_present: u8,
    pub delta_frame_id_n_bits: u8,
    pub frame_id_n_bits: u8,
    pub sb128: u8,
    pub filter_intra: u8,
    pub intra_edge_filter: u8,
    pub inter_intra: u8,
    pub masked_compound: u8,
    pub warped_motion: u8,
    pub dual_filter: u8,
    pub order_hint: u8,
    pub jnt_comp: u8,
    pub ref_frame_mvs: u8,
    pub screen_content_tools: Dav1dAdaptiveBoolean,
    pub force_integer_mv: Dav1dAdaptiveBoolean,
    pub order_hint_n_bits: u8,
    pub super_res: u8,
    pub cdef: u8,
    pub restoration: u8,
    pub ss_hor: u8,
    pub ss_ver: u8,
    pub monochrome: u8,
    pub color_description_present: u8,
    pub separate_uv_delta_q: u8,
    pub film_grain_present: u8,
    pub operating_parameter_info: [Dav1dSequenceHeaderOperatingParameterInfo; 32],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dSequenceHeaderOperatingParameterInfo {
    pub decoder_buffer_delay: u32,
    pub encoder_buffer_delay: u32,
    pub low_delay_mode: u8,
}
pub type Dav1dAdaptiveBoolean = u32;
pub const DAV1D_ADAPTIVE: Dav1dAdaptiveBoolean = 2;
pub const DAV1D_ON: Dav1dAdaptiveBoolean = 1;
pub const DAV1D_OFF: Dav1dAdaptiveBoolean = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dSequenceHeaderOperatingPoint {
    pub major_level: u8,
    pub minor_level: u8,
    pub initial_display_delay: u8,
    pub idc: u16,
    pub tier: u8,
    pub decoder_model_param_present: u8,
    pub display_model_param_present: u8,
}
pub type Dav1dChromaSamplePosition = u32;
pub const DAV1D_CHR_COLOCATED: Dav1dChromaSamplePosition = 2;
pub const DAV1D_CHR_VERTICAL: Dav1dChromaSamplePosition = 1;
pub const DAV1D_CHR_UNKNOWN: Dav1dChromaSamplePosition = 0;
pub type Dav1dMatrixCoefficients = u32;
pub const DAV1D_MC_RESERVED: Dav1dMatrixCoefficients = 255;
pub const DAV1D_MC_ICTCP: Dav1dMatrixCoefficients = 14;
pub const DAV1D_MC_CHROMAT_CL: Dav1dMatrixCoefficients = 13;
pub const DAV1D_MC_CHROMAT_NCL: Dav1dMatrixCoefficients = 12;
pub const DAV1D_MC_SMPTE2085: Dav1dMatrixCoefficients = 11;
pub const DAV1D_MC_BT2020_CL: Dav1dMatrixCoefficients = 10;
pub const DAV1D_MC_BT2020_NCL: Dav1dMatrixCoefficients = 9;
pub const DAV1D_MC_SMPTE_YCGCO: Dav1dMatrixCoefficients = 8;
pub const DAV1D_MC_SMPTE240: Dav1dMatrixCoefficients = 7;
pub const DAV1D_MC_BT601: Dav1dMatrixCoefficients = 6;
pub const DAV1D_MC_BT470BG: Dav1dMatrixCoefficients = 5;
pub const DAV1D_MC_FCC: Dav1dMatrixCoefficients = 4;
pub const DAV1D_MC_UNKNOWN: Dav1dMatrixCoefficients = 2;
pub const DAV1D_MC_BT709: Dav1dMatrixCoefficients = 1;
pub const DAV1D_MC_IDENTITY: Dav1dMatrixCoefficients = 0;
pub type Dav1dTransferCharacteristics = u32;
pub const DAV1D_TRC_RESERVED: Dav1dTransferCharacteristics = 255;
pub const DAV1D_TRC_HLG: Dav1dTransferCharacteristics = 18;
pub const DAV1D_TRC_SMPTE428: Dav1dTransferCharacteristics = 17;
pub const DAV1D_TRC_SMPTE2084: Dav1dTransferCharacteristics = 16;
pub const DAV1D_TRC_BT2020_12BIT: Dav1dTransferCharacteristics = 15;
pub const DAV1D_TRC_BT2020_10BIT: Dav1dTransferCharacteristics = 14;
pub const DAV1D_TRC_SRGB: Dav1dTransferCharacteristics = 13;
pub const DAV1D_TRC_BT1361: Dav1dTransferCharacteristics = 12;
pub const DAV1D_TRC_IEC61966: Dav1dTransferCharacteristics = 11;
pub const DAV1D_TRC_LOG100_SQRT10: Dav1dTransferCharacteristics = 10;
pub const DAV1D_TRC_LOG100: Dav1dTransferCharacteristics = 9;
pub const DAV1D_TRC_LINEAR: Dav1dTransferCharacteristics = 8;
pub const DAV1D_TRC_SMPTE240: Dav1dTransferCharacteristics = 7;
pub const DAV1D_TRC_BT601: Dav1dTransferCharacteristics = 6;
pub const DAV1D_TRC_BT470BG: Dav1dTransferCharacteristics = 5;
pub const DAV1D_TRC_BT470M: Dav1dTransferCharacteristics = 4;
pub const DAV1D_TRC_UNKNOWN: Dav1dTransferCharacteristics = 2;
pub const DAV1D_TRC_BT709: Dav1dTransferCharacteristics = 1;
pub type Dav1dColorPrimaries = u32;
pub const DAV1D_COLOR_PRI_RESERVED: Dav1dColorPrimaries = 255;
pub const DAV1D_COLOR_PRI_EBU3213: Dav1dColorPrimaries = 22;
pub const DAV1D_COLOR_PRI_SMPTE432: Dav1dColorPrimaries = 12;
pub const DAV1D_COLOR_PRI_SMPTE431: Dav1dColorPrimaries = 11;
pub const DAV1D_COLOR_PRI_XYZ: Dav1dColorPrimaries = 10;
pub const DAV1D_COLOR_PRI_BT2020: Dav1dColorPrimaries = 9;
pub const DAV1D_COLOR_PRI_FILM: Dav1dColorPrimaries = 8;
pub const DAV1D_COLOR_PRI_SMPTE240: Dav1dColorPrimaries = 7;
pub const DAV1D_COLOR_PRI_BT601: Dav1dColorPrimaries = 6;
pub const DAV1D_COLOR_PRI_BT470BG: Dav1dColorPrimaries = 5;
pub const DAV1D_COLOR_PRI_BT470M: Dav1dColorPrimaries = 4;
pub const DAV1D_COLOR_PRI_UNKNOWN: Dav1dColorPrimaries = 2;
pub const DAV1D_COLOR_PRI_BT709: Dav1dColorPrimaries = 1;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dData {
    pub data: *const u8,
    pub sz: usize,
    pub ref_0: *mut Dav1dRef,
    pub m: Dav1dDataProps,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dSettings {
    pub n_threads: i32,
    pub max_frame_delay: i32,
    pub apply_grain: i32,
    pub operating_point: i32,
    pub all_layers: i32,
    pub frame_size_limit: u32,
    pub allocator: Dav1dPicAllocator,
    pub logger: Dav1dLogger,
    pub strict_std_compliance: i32,
    pub output_invisible_frames: i32,
    pub inloop_filters: Dav1dInloopFilterType,
    pub decode_frame_type: Dav1dDecodeFrameType,
    pub reserved: [u8; 16],
}
pub type Dav1dDecodeFrameType = u32;
pub const DAV1D_DECODEFRAMETYPE_KEY: Dav1dDecodeFrameType = 3;
pub const DAV1D_DECODEFRAMETYPE_INTRA: Dav1dDecodeFrameType = 2;
pub const DAV1D_DECODEFRAMETYPE_REFERENCE: Dav1dDecodeFrameType = 1;
pub const DAV1D_DECODEFRAMETYPE_ALL: Dav1dDecodeFrameType = 0;
pub type Dav1dInloopFilterType = u32;
pub const DAV1D_INLOOPFILTER_ALL: Dav1dInloopFilterType = 7;
pub const DAV1D_INLOOPFILTER_RESTORATION: Dav1dInloopFilterType = 4;
pub const DAV1D_INLOOPFILTER_CDEF: Dav1dInloopFilterType = 2;
pub const DAV1D_INLOOPFILTER_DEBLOCK: Dav1dInloopFilterType = 1;
pub const DAV1D_INLOOPFILTER_NONE: Dav1dInloopFilterType = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dLogger {
    pub cookie: *mut core::ffi::c_void,
    pub callback: Option<
        unsafe extern "C" fn(
            *mut core::ffi::c_void,
            *const core::ffi::c_char,
            core::ffi::VaList,
        ) -> (),
    >,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dPicAllocator {
    pub cookie: *mut core::ffi::c_void,
    pub alloc_picture_callback: Option<
        unsafe extern "C" fn(
            *mut Dav1dPicture,
            *mut core::ffi::c_void,
        ) -> i32,
    >,
    pub release_picture_callback: Option<
        unsafe extern "C" fn(*mut Dav1dPicture, *mut core::ffi::c_void) -> (),
    >,
}
/// Return this codec's private state, which `avifCodec` holds behind an opaque pointer.
///
/// # Safety
///
/// `codec` must come from [`avifCodecCreateDav1d`].
#[inline(always)]
unsafe fn codecInternal(codec: *mut avifCodec) -> *mut avifCodecInternal {
    (*codec).internal.cast()
}
unsafe extern "C" fn avifDav1dFreeCallback(
    mut buf: *const u8,
    mut cookie: *mut core::ffi::c_void,
) {}
unsafe extern "C" fn avifDav1dLogCallback(
    mut cookie: *mut core::ffi::c_void,
    mut format: *const core::ffi::c_char,
    mut ap: core::ffi::VaList,
) {
    let mut codec: *mut avifCodec = cookie as *mut avifCodec;
    vsnprintf(
        ((*(*codec).diag).error).as_mut_ptr(),
        AVIF_DIAGNOSTICS_ERROR_BUFFER_SIZE as usize,
        format,
        ap,
    );
}
unsafe extern "C" fn dav1dCodecDestroyInternal(mut codec: *mut avifCodec) {
    if (*codecInternal(codec)).hasPicture != 0 {
        dav1d_picture_unref(&mut (*codecInternal(codec)).dav1dPicture);
    }
    if !((*codecInternal(codec)).dav1dContext).is_null() {
        dav1d_close(&mut (*codecInternal(codec)).dav1dContext);
    }
    avifFree((*codec).internal as *mut core::ffi::c_void);
}
unsafe extern "C" fn dav1dCodecGetNextImage(
    mut codec: *mut avifCodec,
    mut sample: *const avifDecodeSample,
    mut alpha: avifBool,
    mut isLimitedRangeAlpha: *mut avifBool,
    mut image: *mut avifImage,
) -> avifBool {
    if ((*codecInternal(codec)).dav1dContext).is_null() {
        let mut dav1dSettings: Dav1dSettings = Dav1dSettings {
            n_threads: 0,
            max_frame_delay: 0,
            apply_grain: 0,
            operating_point: 0,
            all_layers: 0,
            frame_size_limit: 0,
            allocator: Dav1dPicAllocator {
                cookie: 0 as *mut core::ffi::c_void,
                alloc_picture_callback: None,
                release_picture_callback: None,
            },
            logger: Dav1dLogger {
                cookie: 0 as *mut core::ffi::c_void,
                callback: None,
            },
            strict_std_compliance: 0,
            output_invisible_frames: 0,
            inloop_filters: DAV1D_INLOOPFILTER_NONE,
            decode_frame_type: DAV1D_DECODEFRAMETYPE_ALL,
            reserved: [0; 16],
        };
        dav1d_default_settings(&mut dav1dSettings);
        dav1dSettings.max_frame_delay = 1 as i32;
        dav1dSettings.n_threads = if (*codec).maxThreads < 1 as i32 {
            1 as i32
        } else if (256 as i32) < (*codec).maxThreads {
            256 as i32
        } else {
            (*codec).maxThreads
        };
        dav1dSettings.frame_size_limit = (if (::core::mem::size_of::<usize>() as usize)
            < 8 as usize
        {
            if (*codec).imageSizeLimit
                < (8192 as i32 * 8192 as i32) as u32
            {
                (*codec).imageSizeLimit
            } else {
                (8192 as i32 * 8192 as i32) as u32
            }
        } else {
            (*codec).imageSizeLimit
        }) as u32;
        dav1dSettings.logger.cookie = codec as *mut core::ffi::c_void;
        dav1dSettings.logger.callback = Some(
            avifDav1dLogCallback
                as unsafe extern "C" fn(
                    *mut core::ffi::c_void,
                    *const core::ffi::c_char,
                    core::ffi::VaList,
                ) -> (),
        )
            as Option<
                unsafe extern "C" fn(
                    *mut core::ffi::c_void,
                    *const core::ffi::c_char,
                    core::ffi::VaList,
                ) -> (),
            >;
        dav1dSettings.operating_point = (*codec).operatingPoint as i32;
        dav1dSettings.all_layers = (*codec).allLayers as i32;
        if dav1d_open(&mut (*codecInternal(codec)).dav1dContext, &mut dav1dSettings)
            != 0 as i32
        {
            return AVIF_FALSE;
        }
    }
    let mut gotPicture: avifBool = AVIF_FALSE;
    let mut nextFrame: Dav1dPicture = Dav1dPicture {
        seq_hdr: 0 as *mut Dav1dSequenceHeader,
        frame_hdr: 0 as *mut Dav1dFrameHeader,
        data: [0 as *mut core::ffi::c_void; 3],
        stride: [0; 2],
        p: Dav1dPictureParameters {
            w: 0,
            h: 0,
            layout: DAV1D_PIXEL_LAYOUT_I400,
            bpc: 0,
        },
        m: Dav1dDataProps {
            timestamp: 0,
            duration: 0,
            offset: 0,
            size: 0,
            user_data: Dav1dUserData {
                data: 0 as *const u8,
                ref_0: 0 as *mut Dav1dRef,
            },
        },
        content_light: 0 as *mut Dav1dContentLightLevel,
        mastering_display: 0 as *mut Dav1dMasteringDisplay,
        itut_t35: 0 as *mut Dav1dITUTT35,
        n_itut_t35: 0,
        reserved: [0; 4],
        frame_hdr_ref: 0 as *mut Dav1dRef,
        seq_hdr_ref: 0 as *mut Dav1dRef,
        content_light_ref: 0 as *mut Dav1dRef,
        mastering_display_ref: 0 as *mut Dav1dRef,
        itut_t35_ref: 0 as *mut Dav1dRef,
        reserved_ref: [0; 4],
        ref_0: 0 as *mut Dav1dRef,
        allocator_data: 0 as *mut core::ffi::c_void,
    };
    memset(
        &mut nextFrame as *mut Dav1dPicture as *mut core::ffi::c_void,
        0 as i32,
        ::core::mem::size_of::<Dav1dPicture>() as usize,
    );
    let mut dav1dData: Dav1dData = Dav1dData {
        data: 0 as *const u8,
        sz: 0,
        ref_0: 0 as *mut Dav1dRef,
        m: Dav1dDataProps {
            timestamp: 0,
            duration: 0,
            offset: 0,
            size: 0,
            user_data: Dav1dUserData {
                data: 0 as *const u8,
                ref_0: 0 as *mut Dav1dRef,
            },
        },
    };
    if dav1d_data_wrap(
        &mut dav1dData,
        (*sample).data.data,
        (*sample).data.size,
        Some(
            avifDav1dFreeCallback
                as unsafe extern "C" fn(*const u8, *mut core::ffi::c_void) -> (),
        ),
        core::ptr::null_mut(),
    ) != 0 as i32
    {
        return AVIF_FALSE;
    }
    let mut res: i32 = 0;
    loop {
        if !(dav1dData.data).is_null() {
            res = dav1d_send_data((*codecInternal(codec)).dav1dContext, &mut dav1dData);
            if res < 0 as i32 && res != -libc::EAGAIN {
                dav1d_data_unref(&mut dav1dData);
                return AVIF_FALSE;
            }
        }
        res = dav1d_get_picture((*codecInternal(codec)).dav1dContext, &mut nextFrame);
        if res == -libc::EAGAIN {
            if !(dav1dData.data).is_null() {
                continue;
            }
            return AVIF_FALSE;
        } else if res < 0 as i32 {
            if !(dav1dData.data).is_null() {
                dav1d_data_unref(&mut dav1dData);
            }
            return AVIF_FALSE;
        } else if (*sample).spatialID as i32 != AVIF_SPATIAL_ID_UNSET
            && (*sample).spatialID as i32
                != (*nextFrame.frame_hdr).spatial_id as i32
        {
            dav1d_picture_unref(&mut nextFrame);
        } else {
            gotPicture = AVIF_TRUE;
            break;
        }
    }
    if !(dav1dData.data).is_null() {
        dav1d_data_unref(&mut dav1dData);
    }
    let mut bufferedFrame: Dav1dPicture = Dav1dPicture {
        seq_hdr: 0 as *mut Dav1dSequenceHeader,
        frame_hdr: 0 as *mut Dav1dFrameHeader,
        data: [0 as *mut core::ffi::c_void; 3],
        stride: [0; 2],
        p: Dav1dPictureParameters {
            w: 0,
            h: 0,
            layout: DAV1D_PIXEL_LAYOUT_I400,
            bpc: 0,
        },
        m: Dav1dDataProps {
            timestamp: 0,
            duration: 0,
            offset: 0,
            size: 0,
            user_data: Dav1dUserData {
                data: 0 as *const u8,
                ref_0: 0 as *mut Dav1dRef,
            },
        },
        content_light: 0 as *mut Dav1dContentLightLevel,
        mastering_display: 0 as *mut Dav1dMasteringDisplay,
        itut_t35: 0 as *mut Dav1dITUTT35,
        n_itut_t35: 0,
        reserved: [0; 4],
        frame_hdr_ref: 0 as *mut Dav1dRef,
        seq_hdr_ref: 0 as *mut Dav1dRef,
        content_light_ref: 0 as *mut Dav1dRef,
        mastering_display_ref: 0 as *mut Dav1dRef,
        itut_t35_ref: 0 as *mut Dav1dRef,
        reserved_ref: [0; 4],
        ref_0: 0 as *mut Dav1dRef,
        allocator_data: 0 as *mut core::ffi::c_void,
    };
    memset(
        &mut bufferedFrame as *mut Dav1dPicture as *mut core::ffi::c_void,
        0 as i32,
        ::core::mem::size_of::<Dav1dPicture>() as usize,
    );
    loop {
        res = dav1d_get_picture((*codecInternal(codec)).dav1dContext, &mut bufferedFrame);
        if res < 0 as i32 {
            if res != -libc::EAGAIN {
                if gotPicture != 0 {
                    dav1d_picture_unref(&mut nextFrame);
                }
                return AVIF_FALSE;
            }
        } else {
            dav1d_picture_unref(&mut bufferedFrame);
        }
        if !(res == 0 as i32) {
            break;
        }
    }
    if gotPicture != 0 {
        dav1d_picture_unref(&mut (*codecInternal(codec)).dav1dPicture);
        (*codecInternal(codec)).dav1dPicture = nextFrame;
        (*codecInternal(codec)).colorRange = (if (*(*codecInternal(codec))
            .dav1dPicture
            .seq_hdr)
            .color_range as i32 != 0
        {
            AVIF_RANGE_FULL as i32
        } else {
            AVIF_RANGE_LIMITED as i32
        }) as avifRange;
        (*codecInternal(codec)).hasPicture = AVIF_TRUE;
    } else if alpha != 0 && (*codecInternal(codec)).hasPicture != 0 {} else {
        return AVIF_FALSE
    }
    let mut dav1dImage: *mut Dav1dPicture = &mut (*codecInternal(codec)).dav1dPicture;
    let mut isColor: avifBool = (alpha == 0) as i32;
    if isColor != 0 {
        let mut yuvFormat: avifPixelFormat = AVIF_PIXEL_FORMAT_NONE;
        match (*dav1dImage).p.layout as u32 {
            0 => {
                yuvFormat = AVIF_PIXEL_FORMAT_YUV400;
            }
            1 => {
                yuvFormat = AVIF_PIXEL_FORMAT_YUV420;
            }
            2 => {
                yuvFormat = AVIF_PIXEL_FORMAT_YUV422;
            }
            3 => {
                yuvFormat = AVIF_PIXEL_FORMAT_YUV444;
            }
            _ => {}
        }
        (*image).width = (*dav1dImage).p.w as u32;
        (*image).height = (*dav1dImage).p.h as u32;
        (*image).depth = (*dav1dImage).p.bpc as u32;
        (*image).yuvFormat = yuvFormat;
        (*image).yuvRange = (*codecInternal(codec)).colorRange;
        (*image).yuvChromaSamplePosition = (*(*dav1dImage).seq_hdr).chr
            as avifChromaSamplePosition;
        (*image).colorPrimaries = (*(*dav1dImage).seq_hdr).pri as avifColorPrimaries;
        (*image).transferCharacteristics = (*(*dav1dImage).seq_hdr).trc
            as avifTransferCharacteristics;
        (*image).matrixCoefficients = (*(*dav1dImage).seq_hdr).mtrx
            as avifMatrixCoefficients;
        avifImageFreePlanes(
            image,
            AVIF_PLANES_YUV as i32 as avifPlanesFlags,
        );
        let mut yuvPlaneCount: i32 = if yuvFormat as u32
            == AVIF_PIXEL_FORMAT_YUV400 as i32 as u32
        {
            1 as i32
        } else {
            3 as i32
        };
        let mut yuvPlane: i32 = 0 as i32;
        while yuvPlane < yuvPlaneCount {
            (*image).yuvPlanes[yuvPlane as usize] = (*dav1dImage).data[yuvPlane as usize]
                as *mut u8;
            (*image).yuvRowBytes[yuvPlane as usize] = (*dav1dImage)
                .stride[(if yuvPlane == AVIF_CHAN_Y as i32 {
                0 as i32
            } else {
                1 as i32
            }) as usize] as u32;
            yuvPlane += 1;
        }
        (*image).imageOwnsYUVPlanes = AVIF_FALSE;
    } else {
        (*image).width = (*dav1dImage).p.w as u32;
        (*image).height = (*dav1dImage).p.h as u32;
        (*image).depth = (*dav1dImage).p.bpc as u32;
        avifImageFreePlanes(image, AVIF_PLANES_A as i32 as avifPlanesFlags);
        (*image).alphaPlane = (*dav1dImage).data[0 as i32 as usize]
            as *mut u8;
        (*image).alphaRowBytes = (*dav1dImage).stride[0 as i32 as usize]
            as u32;
        *isLimitedRangeAlpha = ((*codecInternal(codec)).colorRange as u32
            == AVIF_RANGE_LIMITED as i32 as u32)
            as i32 as avifBool;
        (*image).imageOwnsAlphaPlane = AVIF_FALSE;
    }
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCodecVersionDav1d")]
pub unsafe extern "C" fn avifCodecVersionDav1d() -> *const core::ffi::c_char {
    return dav1d_version();
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCodecCreateDav1d")]
pub unsafe extern "C" fn avifCodecCreateDav1d() -> *mut avifCodec {
    let mut codec: *mut avifCodec = avifCalloc(
        1 as usize,
        ::core::mem::size_of::<avifCodec>() as usize,
    ) as *mut avifCodec;
    if codec.is_null() {
        return 0 as *mut avifCodec;
    }
    (*codec).getNextImage = Some(
        dav1dCodecGetNextImage
            as unsafe extern "C" fn(
                *mut avifCodec,
                *const avifDecodeSample,
                avifBool,
                *mut avifBool,
                *mut avifImage,
            ) -> avifBool,
    ) as avifCodecGetNextImageFunc;
    (*codec).destroyInternal = Some(
        dav1dCodecDestroyInternal as unsafe extern "C" fn(*mut avifCodec) -> (),
    ) as avifCodecDestroyInternalFunc;
    (*codec).internal = avifCalloc(
        1 as usize,
        ::core::mem::size_of::<avifCodecInternal>() as usize,
    ) as *mut crate::types::avifCodecInternal;
    if ((*codec).internal).is_null() {
        avifFree(codec as *mut core::ffi::c_void);
        return 0 as *mut avifCodec;
    }
    return codec;
}
