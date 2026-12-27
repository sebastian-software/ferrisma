// Copyright © 2018-2024, VideoLAN and dav1d authors
// Copyright © 2018-2024, Two Orioles, LLC
// All rights reserved. BSD-2-Clause; see LICENSES/ in this crate.

//! The C-ABI types and constants that the dav1d modules share.
//!
//! They follow the public and internal headers of the pinned original, in the
//! order of those headers. What depends on the size of a pixel is in
//! `b8/types.rs` and `b16/types.rs`; the original compiles the same headers
//! once per bit depth. `tools/check_dav1d_abi.py` compares every record with
//! the original C layout.

pub use crate::platform::{
    pthread_attr_t, pthread_cond_t, pthread_mutex_t, pthread_once_t, pthread_t,
};

/// A pointer to pixels or coefficients whose size depends on the bit depth of
/// the frame.
///
/// It has no arithmetic of its own: a module must name the element type with
/// [`Self::cast`] first, so offsets cannot be counted in the wrong unit.
#[derive(Copy, Clone)]
#[repr(transparent)]
pub struct BitDepthPtr(*mut core::ffi::c_void);

impl BitDepthPtr {
    #[inline(always)]
    pub fn new<T>(ptr: *mut T) -> Self {
        Self(ptr.cast())
    }
    #[inline(always)]
    pub fn cast<T>(self) -> *mut T {
        self.0.cast()
    }
    #[inline(always)]
    pub fn is_null(self) -> bool {
        self.0.is_null()
    }
}

/// The DSP functions of one bit depth. The original has one `Dav1dDSPContext`,
/// whose function types change with the bit depth of the including file.
#[derive(Copy, Clone)]
#[repr(C)]
pub union Dav1dDSPTables {
    /// Functions for 8 bits per component.
    pub b8: crate::b8::types::Dav1dDSPContext,
    /// Functions for 10 and 12 bits per component.
    pub b16: crate::b16::types::Dav1dDSPContext,
}

// ---- include/dav1d/common.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dUserData {
    pub data: *const u8,
    pub ref_0: *mut Dav1dRef,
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

// ---- include/dav1d/picture.h ----

pub const DAV1D_PICTURE_ALIGNMENT: i32 = 64;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dPictureParameters {
    pub w: i32,
    pub h: i32,
    pub layout: Dav1dPixelLayout,
    pub bpc: i32,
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
pub struct Dav1dPicAllocator {
    pub cookie: *mut core::ffi::c_void,
    pub alloc_picture_callback:
        Option<unsafe extern "C" fn(*mut Dav1dPicture, *mut core::ffi::c_void) -> i32>,
    pub release_picture_callback:
        Option<unsafe extern "C" fn(*mut Dav1dPicture, *mut core::ffi::c_void) -> ()>,
}

// ---- include/dav1d/data.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dData {
    pub data: *const u8,
    pub sz: usize,
    pub ref_0: *mut Dav1dRef,
    pub m: Dav1dDataProps,
}

// ---- include/dav1d/headers.h ----

pub const DAV1D_MAX_TILE_COLS: i32 = 64;
pub const DAV1D_MAX_TILE_ROWS: i32 = 64;
pub const DAV1D_MAX_SEGMENTS: i32 = 8;
pub const DAV1D_PRIMARY_REF_NONE: i32 = 7;

pub type Dav1dObuType = u32;

pub const DAV1D_OBU_SEQ_HDR: Dav1dObuType = 1;
pub const DAV1D_OBU_TD: Dav1dObuType = 2;
pub const DAV1D_OBU_FRAME_HDR: Dav1dObuType = 3;
pub const DAV1D_OBU_TILE_GRP: Dav1dObuType = 4;
pub const DAV1D_OBU_METADATA: Dav1dObuType = 5;
pub const DAV1D_OBU_FRAME: Dav1dObuType = 6;
pub const DAV1D_OBU_REDUNDANT_FRAME_HDR: Dav1dObuType = 7;
pub const DAV1D_OBU_PADDING: Dav1dObuType = 15;

pub type Dav1dTxfmMode = u32;

pub const DAV1D_TX_4X4_ONLY: Dav1dTxfmMode = 0;
pub const DAV1D_TX_LARGEST: Dav1dTxfmMode = 1;
pub const DAV1D_TX_SWITCHABLE: Dav1dTxfmMode = 2;
pub const DAV1D_N_TX_MODES: Dav1dTxfmMode = 3;

pub type Dav1dFilterMode = u32;

pub const DAV1D_FILTER_8TAP_REGULAR: Dav1dFilterMode = 0;
pub const DAV1D_FILTER_8TAP_SMOOTH: Dav1dFilterMode = 1;
pub const DAV1D_FILTER_8TAP_SHARP: Dav1dFilterMode = 2;
pub const DAV1D_N_SWITCHABLE_FILTERS: Dav1dFilterMode = 3;
pub const DAV1D_FILTER_BILINEAR: Dav1dFilterMode = 3;
pub const DAV1D_N_FILTERS: Dav1dFilterMode = 4;
pub const DAV1D_FILTER_SWITCHABLE: Dav1dFilterMode = 4;

pub type Dav1dAdaptiveBoolean = u32;

pub const DAV1D_OFF: Dav1dAdaptiveBoolean = 0;
pub const DAV1D_ON: Dav1dAdaptiveBoolean = 1;
pub const DAV1D_ADAPTIVE: Dav1dAdaptiveBoolean = 2;

pub type Dav1dRestorationType = u32;

pub const DAV1D_RESTORATION_NONE: Dav1dRestorationType = 0;
pub const DAV1D_RESTORATION_SWITCHABLE: Dav1dRestorationType = 1;
pub const DAV1D_RESTORATION_WIENER: Dav1dRestorationType = 2;
pub const DAV1D_RESTORATION_SGRPROJ: Dav1dRestorationType = 3;

pub type Dav1dWarpedMotionType = u32;

pub const DAV1D_WM_TYPE_IDENTITY: Dav1dWarpedMotionType = 0;
pub const DAV1D_WM_TYPE_TRANSLATION: Dav1dWarpedMotionType = 1;
pub const DAV1D_WM_TYPE_ROT_ZOOM: Dav1dWarpedMotionType = 2;
pub const DAV1D_WM_TYPE_AFFINE: Dav1dWarpedMotionType = 3;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dWarpedMotionParamsShear {
    pub alpha: i16,
    pub beta: i16,
    pub gamma: i16,
    pub delta: i16,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub union Dav1dWarpedMotionParamsUnion {
    pub p: Dav1dWarpedMotionParamsShear,
    pub abcd: [i16; 4],
}

impl Dav1dWarpedMotionParamsUnion {
    fn numbers(&self) -> [i16; 4] {
        // SAFETY: both fields are the same four numbers.
        unsafe { self.abcd }
    }
}

impl core::fmt::Debug for Dav1dWarpedMotionParamsUnion {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        self.numbers().fmt(f)
    }
}

impl PartialEq for Dav1dWarpedMotionParamsUnion {
    fn eq(&self, other: &Self) -> bool {
        self.numbers() == other.numbers()
    }
}

impl Eq for Dav1dWarpedMotionParamsUnion {}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Dav1dWarpedMotionParams {
    pub type_0: Dav1dWarpedMotionType,
    pub matrix: [i32; 6],
    pub u: Dav1dWarpedMotionParamsUnion,
}

pub type Dav1dPixelLayout = u32;

pub const DAV1D_PIXEL_LAYOUT_I400: Dav1dPixelLayout = 0;
pub const DAV1D_PIXEL_LAYOUT_I420: Dav1dPixelLayout = 1;
pub const DAV1D_PIXEL_LAYOUT_I422: Dav1dPixelLayout = 2;
pub const DAV1D_PIXEL_LAYOUT_I444: Dav1dPixelLayout = 3;

pub type Dav1dFrameType = u32;

pub const DAV1D_FRAME_TYPE_KEY: Dav1dFrameType = 0;
pub const DAV1D_FRAME_TYPE_INTER: Dav1dFrameType = 1;
pub const DAV1D_FRAME_TYPE_INTRA: Dav1dFrameType = 2;
pub const DAV1D_FRAME_TYPE_SWITCH: Dav1dFrameType = 3;

pub type Dav1dColorPrimaries = u32;

pub const DAV1D_COLOR_PRI_BT709: Dav1dColorPrimaries = 1;
pub const DAV1D_COLOR_PRI_UNKNOWN: Dav1dColorPrimaries = 2;
pub const DAV1D_COLOR_PRI_BT470M: Dav1dColorPrimaries = 4;
pub const DAV1D_COLOR_PRI_BT470BG: Dav1dColorPrimaries = 5;
pub const DAV1D_COLOR_PRI_BT601: Dav1dColorPrimaries = 6;
pub const DAV1D_COLOR_PRI_SMPTE240: Dav1dColorPrimaries = 7;
pub const DAV1D_COLOR_PRI_FILM: Dav1dColorPrimaries = 8;
pub const DAV1D_COLOR_PRI_BT2020: Dav1dColorPrimaries = 9;
pub const DAV1D_COLOR_PRI_XYZ: Dav1dColorPrimaries = 10;
pub const DAV1D_COLOR_PRI_SMPTE431: Dav1dColorPrimaries = 11;
pub const DAV1D_COLOR_PRI_SMPTE432: Dav1dColorPrimaries = 12;
pub const DAV1D_COLOR_PRI_EBU3213: Dav1dColorPrimaries = 22;
pub const DAV1D_COLOR_PRI_RESERVED: Dav1dColorPrimaries = 255;

pub type Dav1dTransferCharacteristics = u32;

pub const DAV1D_TRC_BT709: Dav1dTransferCharacteristics = 1;
pub const DAV1D_TRC_UNKNOWN: Dav1dTransferCharacteristics = 2;
pub const DAV1D_TRC_BT470M: Dav1dTransferCharacteristics = 4;
pub const DAV1D_TRC_BT470BG: Dav1dTransferCharacteristics = 5;
pub const DAV1D_TRC_BT601: Dav1dTransferCharacteristics = 6;
pub const DAV1D_TRC_SMPTE240: Dav1dTransferCharacteristics = 7;
pub const DAV1D_TRC_LINEAR: Dav1dTransferCharacteristics = 8;
pub const DAV1D_TRC_LOG100: Dav1dTransferCharacteristics = 9;
pub const DAV1D_TRC_LOG100_SQRT10: Dav1dTransferCharacteristics = 10;
pub const DAV1D_TRC_IEC61966: Dav1dTransferCharacteristics = 11;
pub const DAV1D_TRC_BT1361: Dav1dTransferCharacteristics = 12;
pub const DAV1D_TRC_SRGB: Dav1dTransferCharacteristics = 13;
pub const DAV1D_TRC_BT2020_10BIT: Dav1dTransferCharacteristics = 14;
pub const DAV1D_TRC_BT2020_12BIT: Dav1dTransferCharacteristics = 15;
pub const DAV1D_TRC_SMPTE2084: Dav1dTransferCharacteristics = 16;
pub const DAV1D_TRC_SMPTE428: Dav1dTransferCharacteristics = 17;
pub const DAV1D_TRC_HLG: Dav1dTransferCharacteristics = 18;
pub const DAV1D_TRC_RESERVED: Dav1dTransferCharacteristics = 255;

pub type Dav1dMatrixCoefficients = u32;

pub const DAV1D_MC_IDENTITY: Dav1dMatrixCoefficients = 0;
pub const DAV1D_MC_BT709: Dav1dMatrixCoefficients = 1;
pub const DAV1D_MC_UNKNOWN: Dav1dMatrixCoefficients = 2;
pub const DAV1D_MC_FCC: Dav1dMatrixCoefficients = 4;
pub const DAV1D_MC_BT470BG: Dav1dMatrixCoefficients = 5;
pub const DAV1D_MC_BT601: Dav1dMatrixCoefficients = 6;
pub const DAV1D_MC_SMPTE240: Dav1dMatrixCoefficients = 7;
pub const DAV1D_MC_SMPTE_YCGCO: Dav1dMatrixCoefficients = 8;
pub const DAV1D_MC_BT2020_NCL: Dav1dMatrixCoefficients = 9;
pub const DAV1D_MC_BT2020_CL: Dav1dMatrixCoefficients = 10;
pub const DAV1D_MC_SMPTE2085: Dav1dMatrixCoefficients = 11;
pub const DAV1D_MC_CHROMAT_NCL: Dav1dMatrixCoefficients = 12;
pub const DAV1D_MC_CHROMAT_CL: Dav1dMatrixCoefficients = 13;
pub const DAV1D_MC_ICTCP: Dav1dMatrixCoefficients = 14;
pub const DAV1D_MC_RESERVED: Dav1dMatrixCoefficients = 255;

pub type Dav1dChromaSamplePosition = u32;

pub const DAV1D_CHR_UNKNOWN: Dav1dChromaSamplePosition = 0;
pub const DAV1D_CHR_VERTICAL: Dav1dChromaSamplePosition = 1;
pub const DAV1D_CHR_COLOCATED: Dav1dChromaSamplePosition = 2;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Dav1dContentLightLevel {
    pub max_content_light_level: u16,
    pub max_frame_average_light_level: u16,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Dav1dMasteringDisplay {
    pub primaries: [[u16; 2]; 3],
    pub white_point: [u16; 2],
    pub max_luminance: u32,
    pub min_luminance: u32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dITUTT35 {
    pub country_code: u8,
    pub country_code_extension_byte: u8,
    pub payload_size: usize,
    pub payload: *mut u8,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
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

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Dav1dSequenceHeaderOperatingParameterInfo {
    pub decoder_buffer_delay: u32,
    pub encoder_buffer_delay: u32,
    pub low_delay_mode: u8,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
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

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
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

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Dav1dSegmentationDataSet {
    pub d: [Dav1dSegmentationData; 8],
    pub preskip: u8,
    pub last_active_segid: i8,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Dav1dLoopfilterModeRefDeltas {
    pub mode_delta: [i8; 2],
    pub ref_delta: [i8; 8],
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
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

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Dav1dFrameHeaderOperatingPoint {
    pub buffer_removal_time: u32,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Dav1dFrameHeaderDeltaLf {
    pub present: u8,
    pub res_log2: u8,
    pub multi: u8,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Dav1dFrameHeaderDeltaQ {
    pub present: u8,
    pub res_log2: u8,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Dav1dFrameHeaderRestoration {
    pub type_0: [Dav1dRestorationType; 3],
    pub unit_size: [u8; 2],
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Dav1dFrameHeaderCdef {
    pub damping: u8,
    pub n_bits: u8,
    pub y_strength: [u8; 8],
    pub uv_strength: [u8; 8],
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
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

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Dav1dFrameHeaderDelta {
    pub q: Dav1dFrameHeaderDeltaQ,
    pub lf: Dav1dFrameHeaderDeltaLf,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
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

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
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

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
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

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Dav1dFrameHeaderSuperRes {
    pub width_scale_denominator: u8,
    pub enabled: u8,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Dav1dFrameHeaderFilmGrain {
    pub data: Dav1dFilmGrainData,
    pub present: u8,
    pub update: u8,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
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

// ---- include/dav1d/dav1d.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dContextRef {
    pub p: Dav1dThreadPicture,
    pub segmap: *mut Dav1dRef,
    pub refmvs: *mut Dav1dRef,
    pub refpoc: [u8; 7],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dContextFrameThread {
    pub out_delayed: *mut Dav1dThreadPicture,
    pub next: u32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dContext {
    pub fc: *mut Dav1dFrameContext,
    pub n_fc: u32,
    pub tc: *mut Dav1dTaskContext,
    pub n_tc: u32,
    pub tile: *mut Dav1dTileGroup,
    pub n_tile_data_alloc: i32,
    pub n_tile_data: i32,
    pub n_tiles: i32,
    pub seq_hdr_pool: *mut Dav1dMemPool,
    pub seq_hdr_ref: *mut Dav1dRef,
    pub seq_hdr: *mut Dav1dSequenceHeader,
    pub frame_hdr_pool: *mut Dav1dMemPool,
    pub frame_hdr_ref: *mut Dav1dRef,
    pub frame_hdr: *mut Dav1dFrameHeader,
    pub content_light_ref: *mut Dav1dRef,
    pub content_light: *mut Dav1dContentLightLevel,
    pub mastering_display_ref: *mut Dav1dRef,
    pub mastering_display: *mut Dav1dMasteringDisplay,
    pub itut_t35_ref: *mut Dav1dRef,
    pub itut_t35: *mut Dav1dITUTT35,
    pub n_itut_t35: i32,
    pub in_0: Dav1dData,
    pub out: Dav1dThreadPicture,
    pub cache: Dav1dThreadPicture,
    pub flush_mem: atomic_int,
    pub flush: *mut atomic_int,
    pub frame_thread: Dav1dContextFrameThread,
    pub task_thread: TaskThreadData,
    pub segmap_pool: *mut Dav1dMemPool,
    pub refmvs_pool: *mut Dav1dMemPool,
    pub refs: [Dav1dContextRef; 8],
    pub cdf_pool: *mut Dav1dMemPool,
    pub cdf: [CdfThreadContext; 8],
    pub dsp: [Dav1dDSPTables; 3],
    pub pal_dsp: Dav1dPalDSPContext,
    pub refmvs_dsp: Dav1dRefmvsDSPContext,
    pub allocator: Dav1dPicAllocator,
    pub apply_grain: i32,
    pub operating_point: i32,
    pub operating_point_idc: u32,
    pub all_layers: i32,
    pub max_spatial_id: i32,
    pub frame_size_limit: u32,
    pub strict_std_compliance: i32,
    pub output_invisible_frames: i32,
    pub inloop_filters: Dav1dInloopFilterType,
    pub decode_frame_type: Dav1dDecodeFrameType,
    pub drain: i32,
    pub frame_flags: PictureFlags,
    pub event_flags: Dav1dEventFlags,
    pub cached_error_props: Dav1dDataProps,
    pub cached_error: i32,
    pub logger: Dav1dLogger,
    pub picture_pool: *mut Dav1dMemPool,
    pub pic_ctx_pool: *mut Dav1dMemPool,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dRef {
    pub data: *mut core::ffi::c_void,
    pub const_data: *const core::ffi::c_void,
    pub ref_cnt: atomic_int,
    pub free_ref: i32,
    pub free_callback: Option<unsafe extern "C" fn(*const u8, *mut core::ffi::c_void) -> ()>,
    pub user_data: *mut core::ffi::c_void,
}

pub const DAV1D_MAX_THREADS: i32 = 256;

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

pub type Dav1dInloopFilterType = u32;

pub const DAV1D_INLOOPFILTER_NONE: Dav1dInloopFilterType = 0;
pub const DAV1D_INLOOPFILTER_DEBLOCK: Dav1dInloopFilterType = 1;
pub const DAV1D_INLOOPFILTER_CDEF: Dav1dInloopFilterType = 2;
pub const DAV1D_INLOOPFILTER_RESTORATION: Dav1dInloopFilterType = 4;
pub const DAV1D_INLOOPFILTER_ALL: Dav1dInloopFilterType = 7;

pub type Dav1dDecodeFrameType = u32;

pub const DAV1D_DECODEFRAMETYPE_ALL: Dav1dDecodeFrameType = 0;
pub const DAV1D_DECODEFRAMETYPE_REFERENCE: Dav1dDecodeFrameType = 1;
pub const DAV1D_DECODEFRAMETYPE_INTRA: Dav1dDecodeFrameType = 2;
pub const DAV1D_DECODEFRAMETYPE_KEY: Dav1dDecodeFrameType = 3;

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

pub type Dav1dEventFlags = u32;

pub const DAV1D_EVENT_FLAG_NEW_SEQUENCE: Dav1dEventFlags = 1;
pub const DAV1D_EVENT_FLAG_NEW_OP_PARAMS_INFO: Dav1dEventFlags = 2;

// ---- include/common/bitdepth.h ----

pub const BITDEPTH_MAX: i32 = 0xff;

// ---- include/common/dump.h ----

pub type FILE = libc::FILE;

// ---- include/compat/gcc/stdatomic.h ----

pub type atomic_int = i32;

pub type atomic_uint = u32;

// ---- include/dav1d/version.h ----

pub const DAV1D_API_VERSION_MAJOR: i32 = 7;
pub const DAV1D_API_VERSION_MINOR: i32 = 0;
pub const DAV1D_API_VERSION_PATCH: i32 = 0;

// ---- src/cdef.h ----

pub type CdefEdgeFlags = u32;

pub const CDEF_HAVE_LEFT: CdefEdgeFlags = 1;
pub const CDEF_HAVE_RIGHT: CdefEdgeFlags = 2;
pub const CDEF_HAVE_TOP: CdefEdgeFlags = 4;
pub const CDEF_HAVE_BOTTOM: CdefEdgeFlags = 8;

// ---- src/cdf.h ----

pub const N_INTRA_PRED_MODES: IntraPredMode = 13;
pub const N_UV_INTRA_PRED_MODES: IntraPredMode = 14;
pub const N_BL_LEVELS: BlockLevel = 5;
pub const N_PARTITIONS: BlockPartition = 10;
pub const N_TX_SIZES: TxfmSize = 5;
pub const N_BS_SIZES: BlockSize = 22;
pub const N_COMP_INTER_PRED_MODES: CompInterPredMode = 8;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct CdfModeContext {
    pub __dav1d_align_uv_mode: [crate::platform::Align32; 0],

    pub uv_mode: [[[u16; 16]; 13]; 2],
    pub __dav1d_align_partition: [crate::platform::Align32; 0],
    pub partition: [[[u16; 16]; 4]; 5],
    pub __dav1d_align_cfl_alpha: [crate::platform::Align32; 0],
    pub cfl_alpha: [[u16; 16]; 6],
    pub __dav1d_align_txtp_inter1: [crate::platform::Align32; 0],
    pub txtp_inter1: [[u16; 16]; 2],
    pub __dav1d_align_txtp_inter2: [crate::platform::Align32; 0],
    pub txtp_inter2: [u16; 16],
    pub __dav1d_align_txtp_intra1: [crate::platform::Align16; 0],
    pub txtp_intra1: [[[u16; 8]; 13]; 2],
    pub __dav1d_align_txtp_intra2: [crate::platform::Align16; 0],
    pub txtp_intra2: [[[u16; 8]; 13]; 3],
    pub __dav1d_align_cfl_sign: [crate::platform::Align16; 0],
    pub cfl_sign: [u16; 8],
    pub __dav1d_align_angle_delta: [crate::platform::Align16; 0],
    pub angle_delta: [[u16; 8]; 8],
    pub __dav1d_align_filter_intra: [crate::platform::Align16; 0],
    pub filter_intra: [u16; 8],
    pub __dav1d_align_seg_id: [crate::platform::Align16; 0],
    pub seg_id: [[u16; 8]; 3],
    pub __dav1d_align_pal_sz: [crate::platform::Align16; 0],
    pub pal_sz: [[[u16; 8]; 7]; 2],
    pub __dav1d_align_color_map: [crate::platform::Align16; 0],
    pub color_map: [[[[u16; 8]; 5]; 7]; 2],
    pub __dav1d_align_txsz: [crate::platform::Align8; 0],
    pub txsz: [[[u16; 4]; 3]; 4],
    pub __dav1d_align_delta_q: [crate::platform::Align8; 0],
    pub delta_q: [u16; 4],
    pub __dav1d_align_delta_lf: [crate::platform::Align8; 0],
    pub delta_lf: [[u16; 4]; 5],
    pub __dav1d_align_restore_switchable: [crate::platform::Align8; 0],
    pub restore_switchable: [u16; 4],
    pub __dav1d_align_restore_wiener: [crate::platform::Align4; 0],
    pub restore_wiener: [u16; 2],
    pub __dav1d_align_restore_sgrproj: [crate::platform::Align4; 0],
    pub restore_sgrproj: [u16; 2],
    pub __dav1d_align_txtp_inter3: [crate::platform::Align4; 0],
    pub txtp_inter3: [[u16; 2]; 4],
    pub __dav1d_align_use_filter_intra: [crate::platform::Align4; 0],
    pub use_filter_intra: [[u16; 2]; 22],
    pub __dav1d_align_txpart: [crate::platform::Align4; 0],
    pub txpart: [[[u16; 2]; 3]; 7],
    pub __dav1d_align_skip: [crate::platform::Align4; 0],
    pub skip: [[u16; 2]; 3],
    pub __dav1d_align_pal_y: [crate::platform::Align4; 0],
    pub pal_y: [[[u16; 2]; 3]; 7],
    pub __dav1d_align_pal_uv: [crate::platform::Align4; 0],
    pub pal_uv: [[u16; 2]; 2],
    pub __dav1d_align_intrabc: [crate::platform::Align4; 0],
    pub intrabc: [u16; 2],
    pub __dav1d_align_y_mode: [crate::platform::Align32; 0],
    pub y_mode: [[u16; 16]; 4],
    pub __dav1d_align_wedge_idx: [crate::platform::Align32; 0],
    pub wedge_idx: [[u16; 16]; 9],
    pub __dav1d_align_comp_inter_mode: [crate::platform::Align16; 0],
    pub comp_inter_mode: [[u16; 8]; 8],
    pub __dav1d_align_filter: [crate::platform::Align8; 0],
    pub filter: [[[u16; 4]; 8]; 2],
    pub __dav1d_align_interintra_mode: [crate::platform::Align8; 0],
    pub interintra_mode: [[u16; 4]; 4],
    pub __dav1d_align_motion_mode: [crate::platform::Align8; 0],
    pub motion_mode: [[u16; 4]; 22],
    pub __dav1d_align_skip_mode: [crate::platform::Align4; 0],
    pub skip_mode: [[u16; 2]; 3],
    pub __dav1d_align_newmv_mode: [crate::platform::Align4; 0],
    pub newmv_mode: [[u16; 2]; 6],
    pub __dav1d_align_globalmv_mode: [crate::platform::Align4; 0],
    pub globalmv_mode: [[u16; 2]; 2],
    pub __dav1d_align_refmv_mode: [crate::platform::Align4; 0],
    pub refmv_mode: [[u16; 2]; 6],
    pub __dav1d_align_drl_bit: [crate::platform::Align4; 0],
    pub drl_bit: [[u16; 2]; 3],
    pub __dav1d_align_intra: [crate::platform::Align4; 0],
    pub intra: [[u16; 2]; 4],
    pub __dav1d_align_comp: [crate::platform::Align4; 0],
    pub comp: [[u16; 2]; 5],
    pub __dav1d_align_comp_dir: [crate::platform::Align4; 0],
    pub comp_dir: [[u16; 2]; 5],
    pub __dav1d_align_jnt_comp: [crate::platform::Align4; 0],
    pub jnt_comp: [[u16; 2]; 6],
    pub __dav1d_align_mask_comp: [crate::platform::Align4; 0],
    pub mask_comp: [[u16; 2]; 6],
    pub __dav1d_align_wedge_comp: [crate::platform::Align4; 0],
    pub wedge_comp: [[u16; 2]; 9],
    pub __dav1d_align_ref_0: [crate::platform::Align4; 0],
    pub ref_0: [[[u16; 2]; 3]; 6],
    pub __dav1d_align_comp_fwd_ref: [crate::platform::Align4; 0],
    pub comp_fwd_ref: [[[u16; 2]; 3]; 3],
    pub __dav1d_align_comp_bwd_ref: [crate::platform::Align4; 0],
    pub comp_bwd_ref: [[[u16; 2]; 3]; 2],
    pub __dav1d_align_comp_uni_ref: [crate::platform::Align4; 0],
    pub comp_uni_ref: [[[u16; 2]; 3]; 3],
    pub __dav1d_align_seg_pred: [crate::platform::Align4; 0],
    pub seg_pred: [[u16; 2]; 3],
    pub __dav1d_align_interintra: [crate::platform::Align4; 0],
    pub interintra: [[u16; 2]; 7],
    pub __dav1d_align_interintra_wedge: [crate::platform::Align4; 0],
    pub interintra_wedge: [[u16; 2]; 7],
    pub __dav1d_align_obmc: [crate::platform::Align4; 0],
    pub obmc: [[u16; 2]; 22],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct CdfCoefContext {
    pub __dav1d_align_eob_bin_16: [crate::platform::Align16; 0],

    pub eob_bin_16: [[[u16; 8]; 2]; 2],
    pub __dav1d_align_eob_bin_32: [crate::platform::Align16; 0],
    pub eob_bin_32: [[[u16; 8]; 2]; 2],
    pub __dav1d_align_eob_bin_64: [crate::platform::Align16; 0],
    pub eob_bin_64: [[[u16; 8]; 2]; 2],
    pub __dav1d_align_eob_bin_128: [crate::platform::Align16; 0],
    pub eob_bin_128: [[[u16; 8]; 2]; 2],
    pub __dav1d_align_eob_bin_256: [crate::platform::Align32; 0],
    pub eob_bin_256: [[[u16; 16]; 2]; 2],
    pub __dav1d_align_eob_bin_512: [crate::platform::Align32; 0],
    pub eob_bin_512: [[u16; 16]; 2],
    pub __dav1d_align_eob_bin_1024: [crate::platform::Align32; 0],
    pub eob_bin_1024: [[u16; 16]; 2],
    pub __dav1d_align_eob_base_tok: [crate::platform::Align8; 0],
    pub eob_base_tok: [[[[u16; 4]; 4]; 2]; 5],
    pub __dav1d_align_base_tok: [crate::platform::Align8; 0],
    pub base_tok: [[[[u16; 4]; 41]; 2]; 5],
    pub __dav1d_align_br_tok: [crate::platform::Align8; 0],
    pub br_tok: [[[[u16; 4]; 21]; 2]; 4],
    pub __dav1d_align_eob_hi_bit: [crate::platform::Align4; 0],
    pub eob_hi_bit: [[[[u16; 2]; 9]; 2]; 5],
    pub __dav1d_align_skip: [crate::platform::Align4; 0],
    pub skip: [[[u16; 2]; 13]; 5],
    pub __dav1d_align_dc_sign: [crate::platform::Align4; 0],
    pub dc_sign: [[[u16; 2]; 3]; 2],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct CdfMvComponent {
    pub __dav1d_align_classes: [crate::platform::Align32; 0],

    pub classes: [u16; 16],
    pub __dav1d_align_sign: [crate::platform::Align4; 0],
    pub sign: [u16; 2],
    pub __dav1d_align_class0: [crate::platform::Align4; 0],
    pub class0: [u16; 2],
    pub __dav1d_align_class0_fp: [crate::platform::Align8; 0],
    pub class0_fp: [[u16; 4]; 2],
    pub __dav1d_align_class0_hp: [crate::platform::Align4; 0],
    pub class0_hp: [u16; 2],
    pub __dav1d_align_classN: [crate::platform::Align4; 0],
    pub classN: [[u16; 2]; 10],
    pub __dav1d_align_classN_fp: [crate::platform::Align8; 0],
    pub classN_fp: [u16; 4],
    pub __dav1d_align_classN_hp: [crate::platform::Align4; 0],
    pub classN_hp: [u16; 2],
}

pub const N_MV_JOINTS: MVJoint = 4;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct CdfMvContext {
    pub comp: [CdfMvComponent; 2],
    pub __dav1d_align_joint: [crate::platform::Align8; 0],
    pub joint: [u16; 4],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct CdfContext {
    pub coef: CdfCoefContext,
    pub m: CdfModeContext,
    pub mv: CdfMvContext,
    pub __dav1d_align_kfym: [crate::platform::Align32; 0],
    pub kfym: [[[u16; 16]; 5]; 5],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub union CdfThreadContextData {
    pub cdf: *mut CdfContext,
    pub qcat: u32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct CdfThreadContext {
    pub ref_0: *mut Dav1dRef,
    pub data: CdfThreadContextData,
    pub progress: *mut atomic_uint,
}

// ---- src/ctx.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub union alias64 {
    pub u64_0: u64,
    pub u8_0: [u8; 8],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub union alias32 {
    pub u32_0: u32,
    pub u8_0: [u8; 4],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub union alias16 {
    pub u16_0: u16,
    pub u8_0: [u8; 2],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub union alias8 {
    pub u8_0: u8,
}

pub type dav1d_memset_pow2_fn = Option<unsafe extern "C" fn(*mut core::ffi::c_void, i32) -> ()>;

// ---- src/env.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct BlockContext {
    pub __dav1d_align_mode: [crate::platform::Align8; 0],

    pub mode: [u8; 32],
    pub __dav1d_align_lcoef: [crate::platform::Align8; 0],
    pub lcoef: [u8; 32],
    pub __dav1d_align_ccoef: [crate::platform::Align8; 0],
    pub ccoef: [[u8; 32]; 2],
    pub __dav1d_align_seg_pred: [crate::platform::Align8; 0],
    pub seg_pred: [u8; 32],
    pub __dav1d_align_skip: [crate::platform::Align8; 0],
    pub skip: [u8; 32],
    pub __dav1d_align_skip_mode: [crate::platform::Align8; 0],
    pub skip_mode: [u8; 32],
    pub __dav1d_align_intra: [crate::platform::Align8; 0],
    pub intra: [u8; 32],
    pub __dav1d_align_comp_type: [crate::platform::Align8; 0],
    pub comp_type: [u8; 32],
    pub __dav1d_align_ref_0: [crate::platform::Align8; 0],
    pub ref_0: [[i8; 32]; 2],
    pub __dav1d_align_filter: [crate::platform::Align8; 0],
    pub filter: [[u8; 32]; 2],
    pub __dav1d_align_tx_intra: [crate::platform::Align8; 0],
    pub tx_intra: [i8; 32],
    pub __dav1d_align_tx: [crate::platform::Align8; 0],
    pub tx: [i8; 32],
    pub __dav1d_align_tx_lpf_y: [crate::platform::Align8; 0],
    pub tx_lpf_y: [u8; 32],
    pub __dav1d_align_tx_lpf_uv: [crate::platform::Align8; 0],
    pub tx_lpf_uv: [u8; 32],
    pub __dav1d_align_partition: [crate::platform::Align8; 0],
    pub partition: [u8; 16],
    pub __dav1d_align_uvmode: [crate::platform::Align8; 0],
    pub uvmode: [u8; 32],
    pub __dav1d_align_pal_sz: [crate::platform::Align8; 0],
    pub pal_sz: [u8; 32],
}

pub const PARTITION_H: BlockPartition = 1;
pub const PARTITION_SPLIT: BlockPartition = 3;
pub const PARTITION_T_LEFT_SPLIT: BlockPartition = 6;
pub const BL_128X128: BlockLevel = 0;
pub const PARTITION_H4: BlockPartition = 8;
pub const PARTITION_V: BlockPartition = 2;
pub const PARTITION_T_TOP_SPLIT: BlockPartition = 4;
pub const PARTITION_V4: BlockPartition = 9;
pub const PARTITION_T_RIGHT_SPLIT: BlockPartition = 7;
pub const TX_32X32: TxfmSize = 3;
pub const IDTX: TxfmType = 9;
pub const DCT_DCT: TxfmType = 0;
pub const TX_16X16: TxfmSize = 2;
pub const H_FLIPADST: TxfmType = 15;
pub const V_FLIPADST: TxfmType = 14;
pub const H_ADST: TxfmType = 13;
pub const V_ADST: TxfmType = 12;
pub const COMP_INTER_NONE: CompInterType = 0;
pub const COMP_INTER_AVG: CompInterType = 2;
pub const COMP_INTER_SEG: CompInterType = 3;

// ---- src/filmgrain.h ----

pub const GRAIN_WIDTH: i32 = 82;
pub const GRAIN_HEIGHT: i32 = 73;
pub const FG_BLOCK_SIZE: i32 = 32;
pub const SCALING_SIZE: i32 = 256;

// ---- src/getbits.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct GetBits {
    pub state: u64,
    pub bits_left: i32,
    pub error: i32,
    pub ptr: *const u8,
    pub ptr_start: *const u8,
    pub ptr_end: *const u8,
}

// ---- src/internal.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dFrameContextTaskThreadPendingTasks {
    pub merge: atomic_int,
    pub lock: pthread_mutex_t,
    pub head: *mut Dav1dTask,
    pub tail: *mut Dav1dTask,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dFrameContextTaskThread {
    pub lock: pthread_mutex_t,
    pub cond: pthread_cond_t,
    pub ttd: *mut TaskThreadData,
    pub tasks: *mut Dav1dTask,
    pub tile_tasks: [*mut Dav1dTask; 2],
    pub init_task: Dav1dTask,
    pub num_tasks: i32,
    pub num_tile_tasks: i32,
    pub init_done: atomic_int,
    pub done: [atomic_int; 2],
    pub retval: i32,
    pub update_set: i32,
    pub error: atomic_int,
    pub task_counter: atomic_int,
    pub task_head: *mut Dav1dTask,
    pub task_tail: *mut Dav1dTask,
    pub task_cur_prev: *mut Dav1dTask,
    pub pending_tasks: Dav1dFrameContextTaskThreadPendingTasks,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dFrameContextLf {
    pub level: *mut [u8; 4],
    pub mask: *mut Av1Filter,
    pub lr_mask: *mut Av1Restoration,
    pub mask_sz: i32,
    pub lr_mask_sz: i32,
    pub cdef_buf_plane_sz: [i32; 2],
    pub cdef_buf_sbh: i32,
    pub lr_buf_plane_sz: [i32; 2],
    pub re_sz: i32,
    pub lim_lut: Av1FilterLUT,
    pub __dav1d_align_lvl: [crate::platform::Align16; 0],
    pub lvl: [[[[u8; 2]; 8]; 4]; 8],
    pub last_sharpness: i32,
    pub tx_lpf_right_edge: [*mut u8; 2],
    pub cdef_line_buf: *mut u8,
    pub lr_line_buf: *mut u8,
    pub cdef_line: [[BitDepthPtr; 3]; 2],
    pub cdef_lpf_line: [BitDepthPtr; 3],
    pub lr_lpf_line: [BitDepthPtr; 3],
    pub start_of_tile_row: *mut u8,
    pub start_of_tile_row_sz: i32,
    pub need_cdef_lpf_copy: i32,
    pub p: [BitDepthPtr; 3],
    pub sr_p: [BitDepthPtr; 3],
    pub restore_planes: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dFrameContextFrameThread {
    pub next_tile_row: [i32; 2],
    pub entropy_progress: atomic_int,
    pub deblock_progress: atomic_int,
    pub frame_progress: *mut atomic_uint,
    pub copy_lpf_progress: *mut atomic_uint,
    pub b: *mut Av1Block,
    pub cbi: *mut i16,
    pub pal: BitDepthPtr,
    pub pal_idx: *mut u8,
    pub cf: BitDepthPtr,
    pub prog_sz: i32,
    pub cbi_sz: i32,
    pub pal_sz: i32,
    pub pal_idx_sz: i32,
    pub cf_sz: i32,
    pub tile_start_off: *mut u32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dFrameContextBdFn {
    pub recon_b_intra: recon_b_intra_fn,
    pub recon_b_inter: recon_b_inter_fn,
    pub filter_sbrow: filter_sbrow_fn,
    pub filter_sbrow_deblock_cols: filter_sbrow_fn,
    pub filter_sbrow_deblock_rows: filter_sbrow_fn,
    pub filter_sbrow_cdef: Option<unsafe extern "C" fn(*mut Dav1dTaskContext, i32) -> ()>,
    pub filter_sbrow_resize: filter_sbrow_fn,
    pub filter_sbrow_lr: filter_sbrow_fn,
    pub backup_ipred_edge: backup_ipred_edge_fn,
    pub read_coef_blocks: read_coef_blocks_fn,
    pub copy_pal_block_y: copy_pal_block_fn,
    pub copy_pal_block_uv: copy_pal_block_fn,
    pub read_pal_plane: read_pal_plane_fn,
    pub read_pal_uv: read_pal_uv_fn,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dFrameContext {
    pub seq_hdr_ref: *mut Dav1dRef,
    pub seq_hdr: *mut Dav1dSequenceHeader,
    pub frame_hdr_ref: *mut Dav1dRef,
    pub frame_hdr: *mut Dav1dFrameHeader,
    pub refp: [Dav1dThreadPicture; 7],
    pub cur: Dav1dPicture,
    pub sr_cur: Dav1dThreadPicture,
    pub mvs_ref: *mut Dav1dRef,
    pub mvs: *mut refmvs_temporal_block,
    pub ref_mvs: [*mut refmvs_temporal_block; 7],
    pub ref_mvs_ref: [*mut Dav1dRef; 7],
    pub cur_segmap_ref: *mut Dav1dRef,
    pub prev_segmap_ref: *mut Dav1dRef,
    pub cur_segmap: *mut u8,
    pub prev_segmap: *const u8,
    pub refpoc: [u8; 7],
    pub refrefpoc: [[u8; 7]; 7],
    pub gmv_warp_allowed: [u8; 7],
    pub in_cdf: CdfThreadContext,
    pub out_cdf: CdfThreadContext,
    pub tile: *mut Dav1dTileGroup,
    pub n_tile_data_alloc: i32,
    pub n_tile_data: i32,
    pub svc: [[ScalableMotionParams; 2]; 7],
    pub resize_step: [i32; 2],
    pub resize_start: [i32; 2],
    pub c: *const Dav1dContext,
    pub ts: *mut Dav1dTileState,
    pub n_ts: i32,
    pub dsp: *const Dav1dDSPTables,
    pub bd_fn: Dav1dFrameContextBdFn,
    pub ipred_edge_sz: i32,
    pub ipred_edge: [BitDepthPtr; 3],
    pub b4_stride: isize,
    pub w4: i32,
    pub h4: i32,
    pub bw: i32,
    pub bh: i32,
    pub sb128w: i32,
    pub sb128h: i32,
    pub sbh: i32,
    pub sb_shift: i32,
    pub sb_step: i32,
    pub sr_sb128w: i32,
    pub dq: [[[u16; 2]; 3]; 8],
    pub qm: [[*const u8; 3]; 19],
    pub a: *mut BlockContext,
    pub a_sz: i32,
    pub rf: refmvs_frame,
    pub jnt_weights: [[u8; 7]; 7],
    pub bitdepth_max: i32,
    pub frame_thread: Dav1dFrameContextFrameThread,
    pub lf: Dav1dFrameContextLf,
    pub task_thread: Dav1dFrameContextTaskThread,
    pub tile_thread: FrameTileThreadData,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub union Dav1dTileStateLastDeltaLf {
    pub i8_0: [i8; 4],
    pub u32_0: u32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dTileStateFrameThread {
    pub pal_idx: *mut u8,
    pub cbi: *mut i16,
    pub cf: BitDepthPtr,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dTileStateTiling {
    pub col_start: i32,
    pub col_end: i32,
    pub row_start: i32,
    pub row_end: i32,
    pub col: i32,
    pub row: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dTileState {
    pub cdf: CdfContext,
    pub msac: MsacContext,
    pub tiling: Dav1dTileStateTiling,
    pub progress: [atomic_int; 2],
    pub frame_thread: [Dav1dTileStateFrameThread; 2],
    pub lowest_pixel: *mut [[i32; 2]; 7],
    pub dqmem: [[[u16; 2]; 3]; 8],
    pub dq: *const [[u16; 2]; 3],
    pub last_qidx: i32,
    pub last_delta_lf: Dav1dTileStateLastDeltaLf,
    pub __dav1d_align_lflvlmem: [crate::platform::Align16; 0],
    pub lflvlmem: [[[[u8; 2]; 8]; 4]; 8],
    pub lflvl: *const [[[u8; 2]; 8]; 4],
    pub lr_ref: [*mut Av1RestorationUnit; 3],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dTaskContextScratchEdge16bpc {
    pub interintra_16bpc: [u16; 4096],
    pub edge_16bpc: [u16; 257],
    pub __dav1d_align_pal_16bpc: [crate::platform::Align16; 0],
    pub pal_16bpc: [[u16; 8]; 3],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dTaskContextScratchEdge8bpc {
    pub interintra_8bpc: [u8; 4096],
    pub edge_8bpc: [u8; 257],
    pub __dav1d_align_pal_8bpc: [crate::platform::Align8; 0],
    pub pal_8bpc: [[u8; 8]; 3],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dTaskContextScratchPalette {
    pub pal_order: [[u8; 8]; 64],
    pub pal_ctx: [u8; 64],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dTaskContextScratchCompound {
    pub compinter: [[i16; 16384]; 2],
    pub seg_mask: [u8; 16384],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub union Dav1dTaskContextScratchEdge {
    pub c2rust_unnamed: Dav1dTaskContextScratchEdge8bpc,
    pub c2rust_unnamed_0: Dav1dTaskContextScratchEdge16bpc,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub union Dav1dTaskContextScratchChroma {
    pub ac: [i16; 1024],
    pub txtp_map: [u8; 1024],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub union Dav1dTaskContextScratchLevels {
    pub levels: [u8; 1088],
    pub c2rust_unnamed: Dav1dTaskContextScratchPalette,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub union Dav1dTaskContextScratchEmuEdge {
    pub emu_edge_8bpc: [u8; 84160],
    pub emu_edge_16bpc: [u16; 84160],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub union Dav1dTaskContextScratchInterPrediction {
    pub lap_8bpc: [u8; 4096],
    pub lap_16bpc: [u16; 4096],
    pub c2rust_unnamed: Dav1dTaskContextScratchCompound,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dTaskContextScratchIntra {
    pub c2rust_unnamed: Dav1dTaskContextScratchLevels,
    pub c2rust_unnamed_0: Dav1dTaskContextScratchChroma,
    pub pal_idx_y: [u8; 2048],
    pub pal_idx_uv: [u8; 4096],
    pub c2rust_unnamed_1: Dav1dTaskContextScratchEdge,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dTaskContextScratchInter {
    pub c2rust_unnamed: Dav1dTaskContextScratchInterPrediction,
    pub c2rust_unnamed_0: Dav1dTaskContextScratchEmuEdge,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dTaskContextTaskThread {
    pub td: thread_data,
    pub ttd: *mut TaskThreadData,
    pub fttd: *mut FrameTileThreadData,
    pub flushed: i32,
    pub die: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dTaskContextFrameThread {
    pub pass: i32,
}

#[derive(Copy, Clone)]
#[repr(C, align(64))]
pub union Dav1dTaskContextScratch {
    pub c2rust_unnamed: Dav1dTaskContextScratchInter,
    pub c2rust_unnamed_0: Dav1dTaskContextScratchIntra,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub union Dav1dTaskContextPalettes {
    pub al_pal_8bpc: [[[[u8; 8]; 3]; 32]; 2],
    pub al_pal_16bpc: [[[[u16; 8]; 3]; 32]; 2],
}

#[derive(Copy, Clone)]
#[repr(C, align(64))]
pub union Dav1dTaskContextCoefs {
    pub cf_8bpc: [i16; 1024],
    pub cf_16bpc: [i32; 1024],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dTaskContext {
    pub c: *const Dav1dContext,
    pub f: *const Dav1dFrameContext,
    pub ts: *mut Dav1dTileState,
    pub bx: i32,
    pub by: i32,
    pub l: BlockContext,
    pub a: *mut BlockContext,
    pub rt: refmvs_tile,
    pub c2rust_unnamed: Dav1dTaskContextCoefs,
    pub c2rust_unnamed_0: Dav1dTaskContextPalettes,
    pub pal_sz_uv: [[u8; 32]; 2],
    pub scratch: Dav1dTaskContextScratch,
    pub warpmv: Dav1dWarpedMotionParams,
    pub lf_mask: *mut Av1Filter,
    pub top_pre_cdef_toggle: i32,
    pub cur_sb_cdef_idx_ptr: *mut i8,
    pub tl_4x4_filter: Filter2d,
    pub frame_thread: Dav1dTaskContextFrameThread,
    pub task_thread: Dav1dTaskContextTaskThread,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dTask {
    pub frame_idx: u32,
    pub type_0: TaskType,
    pub sby: i32,
    pub recon_progress: i32,
    pub deblock_progress: i32,
    pub deps_skip: i32,
    pub next: *mut Dav1dTask,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dTileGroup {
    pub data: Dav1dData,
    pub start: i32,
    pub end: i32,
}

pub type TaskType = u32;

pub const DAV1D_TASK_TYPE_INIT: TaskType = 0;
pub const DAV1D_TASK_TYPE_INIT_CDF: TaskType = 1;
pub const DAV1D_TASK_TYPE_TILE_ENTROPY: TaskType = 2;
pub const DAV1D_TASK_TYPE_ENTROPY_PROGRESS: TaskType = 3;
pub const DAV1D_TASK_TYPE_TILE_RECONSTRUCTION: TaskType = 4;
pub const DAV1D_TASK_TYPE_DEBLOCK_COLS: TaskType = 5;
pub const DAV1D_TASK_TYPE_DEBLOCK_ROWS: TaskType = 6;
pub const DAV1D_TASK_TYPE_CDEF: TaskType = 7;
pub const DAV1D_TASK_TYPE_SUPER_RESOLUTION: TaskType = 8;
pub const DAV1D_TASK_TYPE_LOOP_RESTORATION: TaskType = 9;
pub const DAV1D_TASK_TYPE_RECONSTRUCTION_PROGRESS: TaskType = 10;
pub const DAV1D_TASK_TYPE_FG_PREP: TaskType = 11;
pub const DAV1D_TASK_TYPE_FG_APPLY: TaskType = 12;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TaskThreadDataDelayedFgTables16bpc {
    pub __dav1d_align_grain_lut_16bpc: [crate::platform::Align16; 0],

    pub grain_lut_16bpc: [[[i16; 82]; 74]; 3],
    pub __dav1d_align_scaling_16bpc: [crate::platform::Align64; 0],
    pub scaling_16bpc: [[u8; 4096]; 3],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TaskThreadDataDelayedFgTables8bpc {
    pub __dav1d_align_grain_lut_8bpc: [crate::platform::Align16; 0],

    pub grain_lut_8bpc: [[[i8; 82]; 74]; 3],
    pub __dav1d_align_scaling_8bpc: [crate::platform::Align64; 0],
    pub scaling_8bpc: [[u8; 256]; 3],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub union TaskThreadDataDelayedFgTables {
    pub c2rust_unnamed: TaskThreadDataDelayedFgTables8bpc,
    pub c2rust_unnamed_0: TaskThreadDataDelayedFgTables16bpc,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TaskThreadDataDelayedFg {
    pub exec: i32,
    pub finished: i32,
    pub cond: pthread_cond_t,
    pub in_0: *const Dav1dPicture,
    pub out: *mut Dav1dPicture,
    pub type_0: TaskType,
    pub progress: [atomic_int; 2],
    pub c2rust_unnamed: TaskThreadDataDelayedFgTables,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TaskThreadData {
    pub lock: pthread_mutex_t,
    pub cond: pthread_cond_t,
    pub first: atomic_uint,
    pub cur: u32,
    pub reset_task_cur: atomic_uint,
    pub cond_signaled: atomic_int,
    pub delayed_fg: TaskThreadDataDelayedFg,
    pub inited: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct ScalableMotionParams {
    pub scale: i32,
    pub step: i32,
}

pub const N_RECT_TX_SIZES: RectTxfmSize = 19;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct FrameTileThreadData {
    pub lowest_pixel_mem: *mut [[i32; 2]; 7],
    pub lowest_pixel_mem_sz: i32,
}

// ---- src/intra_edge.h ----

pub type EdgeFlags = u32;

pub const EDGE_I444_TOP_HAS_RIGHT: EdgeFlags = 1;
pub const EDGE_I422_TOP_HAS_RIGHT: EdgeFlags = 2;
pub const EDGE_I420_TOP_HAS_RIGHT: EdgeFlags = 4;
pub const EDGE_I444_LEFT_HAS_BOTTOM: EdgeFlags = 8;
pub const EDGE_I422_LEFT_HAS_BOTTOM: EdgeFlags = 16;
pub const EDGE_I420_LEFT_HAS_BOTTOM: EdgeFlags = 32;
pub const EDGE_ALL_TOP_HAS_RIGHT: EdgeFlags = 7;
pub const EDGE_ALL_LEFT_HAS_BOTTOM: EdgeFlags = 56;
pub const EDGE_ALL_TR_AND_BL: EdgeFlags = 63;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct EdgeNode {
    pub o: u8,
    pub h: [u8; 2],
    pub v: [u8; 2],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct EdgeTip {
    pub node: EdgeNode,
    pub split: [u8; 3],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct EdgeBranch {
    pub node: EdgeNode,
    pub h4: u8,
    pub v4: u8,
    pub split_offset: [u16; 4],
}

// ---- src/ipred.h ----

pub const N_IMPL_INTRA_PRED_MODES: IntraPredMode = 14;
pub const DC_128_PRED: IntraPredMode = 5;

// ---- src/ipred_prepare.h ----

pub const ANGLE_SMOOTH_EDGE_FLAG: i32 = 512;
pub const SMOOTH_PRED: IntraPredMode = 9;
pub const SMOOTH_H_PRED: IntraPredMode = 11;
pub const SMOOTH_V_PRED: IntraPredMode = 10;

// ---- src/itx.h ----

pub const N_TX_TYPES_PLUS_LL: TxfmType = 17;
pub const ADST_DCT: TxfmType = 1;
pub const FLIPADST_DCT: TxfmType = 4;
pub const H_DCT: TxfmType = 11;
pub const DCT_ADST: TxfmType = 2;
pub const ADST_ADST: TxfmType = 3;
pub const FLIPADST_ADST: TxfmType = 8;
pub const DCT_FLIPADST: TxfmType = 5;
pub const ADST_FLIPADST: TxfmType = 7;
pub const FLIPADST_FLIPADST: TxfmType = 6;
pub const V_DCT: TxfmType = 10;
pub const WHT_WHT: TxfmType = 16;

// ---- src/itx_1d.h ----

pub type Tx1dType = u32;

pub const DCT: Tx1dType = 0;
pub const ADST: Tx1dType = 1;
pub const IDENTITY: Tx1dType = 2;
pub const FLIPADST: Tx1dType = 3;
pub const N_TX_1D_TYPES: Tx1dType = 4;

pub type itx_1d_fn = Option<unsafe extern "C" fn(*mut i32, isize, i32, i32) -> ()>;

pub const N_TX_TYPES: TxfmType = 16;

// ---- src/levels.h ----

pub type ObuMetaType = u32;

pub const OBU_META_HDR_CLL: ObuMetaType = 1;
pub const OBU_META_HDR_MDCV: ObuMetaType = 2;
pub const OBU_META_SCALABILITY: ObuMetaType = 3;
pub const OBU_META_ITUT_T35: ObuMetaType = 4;
pub const OBU_META_TIMECODE: ObuMetaType = 5;

pub type TxfmSize = u32;

pub const TX_4X4: TxfmSize = 0;
pub const TX_8X8: TxfmSize = 1;
pub const TX_64X64: TxfmSize = 4;

pub type BlockLevel = u32;

pub const BL_64X64: BlockLevel = 1;
pub const BL_32X32: BlockLevel = 2;
pub const BL_16X16: BlockLevel = 3;
pub const BL_8X8: BlockLevel = 4;

pub type RectTxfmSize = u32;

pub const RTX_4X8: RectTxfmSize = 5;
pub const RTX_8X4: RectTxfmSize = 6;
pub const RTX_8X16: RectTxfmSize = 7;
pub const RTX_16X8: RectTxfmSize = 8;
pub const RTX_16X32: RectTxfmSize = 9;
pub const RTX_32X16: RectTxfmSize = 10;
pub const RTX_32X64: RectTxfmSize = 11;
pub const RTX_64X32: RectTxfmSize = 12;
pub const RTX_4X16: RectTxfmSize = 13;
pub const RTX_16X4: RectTxfmSize = 14;
pub const RTX_8X32: RectTxfmSize = 15;
pub const RTX_32X8: RectTxfmSize = 16;
pub const RTX_16X64: RectTxfmSize = 17;
pub const RTX_64X16: RectTxfmSize = 18;

pub type TxfmType = u32;

pub type TxClass = u32;

pub const TX_CLASS_2D: TxClass = 0;
pub const TX_CLASS_H: TxClass = 1;
pub const TX_CLASS_V: TxClass = 2;

pub type IntraPredMode = u32;

pub const DC_PRED: IntraPredMode = 0;
pub const VERT_PRED: IntraPredMode = 1;
pub const HOR_PRED: IntraPredMode = 2;
pub const DIAG_DOWN_LEFT_PRED: IntraPredMode = 3;
pub const DIAG_DOWN_RIGHT_PRED: IntraPredMode = 4;
pub const VERT_RIGHT_PRED: IntraPredMode = 5;
pub const HOR_DOWN_PRED: IntraPredMode = 6;
pub const HOR_UP_PRED: IntraPredMode = 7;
pub const VERT_LEFT_PRED: IntraPredMode = 8;
pub const PAETH_PRED: IntraPredMode = 12;
pub const CFL_PRED: IntraPredMode = 13;
pub const LEFT_DC_PRED: IntraPredMode = 3;
pub const TOP_DC_PRED: IntraPredMode = 4;
pub const Z1_PRED: IntraPredMode = 6;
pub const Z2_PRED: IntraPredMode = 7;
pub const Z3_PRED: IntraPredMode = 8;
pub const FILTER_PRED: IntraPredMode = 13;

pub type InterIntraPredMode = u32;

pub const II_DC_PRED: InterIntraPredMode = 0;
pub const II_VERT_PRED: InterIntraPredMode = 1;
pub const II_HOR_PRED: InterIntraPredMode = 2;
pub const II_SMOOTH_PRED: InterIntraPredMode = 3;
pub const N_INTER_INTRA_PRED_MODES: InterIntraPredMode = 4;

pub type BlockPartition = u32;

pub const PARTITION_NONE: BlockPartition = 0;
pub const PARTITION_T_BOTTOM_SPLIT: BlockPartition = 5;
pub const N_SUB8X8_PARTITIONS: BlockPartition = 4;

pub type BlockSize = u32;

pub const BS_128x128: BlockSize = 0;
pub const BS_128x64: BlockSize = 1;
pub const BS_64x128: BlockSize = 2;
pub const BS_64x64: BlockSize = 3;
pub const BS_64x32: BlockSize = 4;
pub const BS_64x16: BlockSize = 5;
pub const BS_32x64: BlockSize = 6;
pub const BS_32x32: BlockSize = 7;
pub const BS_32x16: BlockSize = 8;
pub const BS_32x8: BlockSize = 9;
pub const BS_16x64: BlockSize = 10;
pub const BS_16x32: BlockSize = 11;
pub const BS_16x16: BlockSize = 12;
pub const BS_16x8: BlockSize = 13;
pub const BS_16x4: BlockSize = 14;
pub const BS_8x32: BlockSize = 15;
pub const BS_8x16: BlockSize = 16;
pub const BS_8x8: BlockSize = 17;
pub const BS_8x4: BlockSize = 18;
pub const BS_4x16: BlockSize = 19;
pub const BS_4x8: BlockSize = 20;
pub const BS_4x4: BlockSize = 21;

pub type Filter2d = u32;

pub const FILTER_2D_8TAP_REGULAR: Filter2d = 0;
pub const FILTER_2D_8TAP_REGULAR_SMOOTH: Filter2d = 1;
pub const FILTER_2D_8TAP_REGULAR_SHARP: Filter2d = 2;
pub const FILTER_2D_8TAP_SHARP_REGULAR: Filter2d = 3;
pub const FILTER_2D_8TAP_SHARP_SMOOTH: Filter2d = 4;
pub const FILTER_2D_8TAP_SHARP: Filter2d = 5;
pub const FILTER_2D_8TAP_SMOOTH_REGULAR: Filter2d = 6;
pub const FILTER_2D_8TAP_SMOOTH: Filter2d = 7;
pub const FILTER_2D_8TAP_SMOOTH_SHARP: Filter2d = 8;
pub const FILTER_2D_BILINEAR: Filter2d = 9;
pub const N_2D_FILTERS: Filter2d = 10;

pub type MVJoint = u32;

pub const MV_JOINT_ZERO: MVJoint = 0;
pub const MV_JOINT_H: MVJoint = 1;
pub const MV_JOINT_V: MVJoint = 2;
pub const MV_JOINT_HV: MVJoint = 3;

pub type InterPredMode = u32;

pub const NEARESTMV: InterPredMode = 0;
pub const NEARMV: InterPredMode = 1;
pub const GLOBALMV: InterPredMode = 2;
pub const NEWMV: InterPredMode = 3;
pub const N_INTER_PRED_MODES: InterPredMode = 4;

pub type DRL_PROXIMITY = u32;

pub const NEAREST_DRL: DRL_PROXIMITY = 0;
pub const NEARER_DRL: DRL_PROXIMITY = 1;
pub const NEAR_DRL: DRL_PROXIMITY = 2;
pub const NEARISH_DRL: DRL_PROXIMITY = 3;

pub type CompInterPredMode = u32;

pub const NEARESTMV_NEARESTMV: CompInterPredMode = 0;
pub const NEARMV_NEARMV: CompInterPredMode = 1;
pub const NEARESTMV_NEWMV: CompInterPredMode = 2;
pub const NEWMV_NEARESTMV: CompInterPredMode = 3;
pub const NEARMV_NEWMV: CompInterPredMode = 4;
pub const NEWMV_NEARMV: CompInterPredMode = 5;
pub const GLOBALMV_GLOBALMV: CompInterPredMode = 6;
pub const NEWMV_NEWMV: CompInterPredMode = 7;

pub type CompInterType = u32;

pub const COMP_INTER_WEIGHTED_AVG: CompInterType = 1;
pub const COMP_INTER_WEDGE: CompInterType = 4;

pub type InterIntraType = u32;

pub const INTER_INTRA_NONE: InterIntraType = 0;
pub const INTER_INTRA_BLEND: InterIntraType = 1;
pub const INTER_INTRA_WEDGE: InterIntraType = 2;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct mv_yx {
    pub y: i16,
    pub x: i16,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub union mv {
    pub c2rust_unnamed: mv_yx,
    pub n: u32,
}

pub type MotionMode = u32;

pub const MM_TRANSLATION: MotionMode = 0;
pub const MM_OBMC: MotionMode = 1;
pub const MM_WARP: MotionMode = 2;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Av1BlockInterWarp {
    pub mv2d: mv,
    pub matrix: [i16; 4],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Av1BlockInterMv {
    pub mv: [mv; 2],
    pub wedge_idx: u8,
    pub mask_sign: u8,
    pub interintra_mode: u8,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub union Av1BlockInterMotion {
    pub c2rust_unnamed: Av1BlockInterMv,
    pub c2rust_unnamed_0: Av1BlockInterWarp,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Av1BlockInter {
    pub c2rust_unnamed: Av1BlockInterMotion,
    pub comp_type: u8,
    pub inter_mode: u8,
    pub motion_mode: u8,
    pub drl_idx: u8,
    pub ref_0: [i8; 2],
    pub max_ytx: u8,
    pub filter2d: u8,
    pub interintra_type: u8,
    pub tx_split0: u8,
    pub tx_split1: u16,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Av1BlockIntra {
    pub y_mode: u8,
    pub uv_mode: u8,
    pub tx: u8,
    pub pal_sz: [u8; 2],
    pub y_angle: i8,
    pub uv_angle: i8,
    pub cfl_alpha: [i8; 2],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub union Av1BlockPrediction {
    pub c2rust_unnamed: Av1BlockIntra,
    pub c2rust_unnamed_0: Av1BlockInter,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Av1Block {
    pub bl: u8,
    pub bs: u8,
    pub bp: u8,
    pub intra: u8,
    pub seg_id: u8,
    pub skip_mode: u8,
    pub skip: u8,
    pub uvtx: u8,
    pub c2rust_unnamed: Av1BlockPrediction,
}

// ---- src/lf_mask.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Av1FilterLUT {
    pub __dav1d_align_e: [crate::platform::Align16; 0],

    pub e: [u8; 64],
    pub __dav1d_align_i: [crate::platform::Align16; 0],
    pub i: [u8; 64],
    pub __dav1d_align_sharp: [crate::platform::Align16; 0],
    pub sharp: [u64; 2],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Av1RestorationUnit {
    pub type_0: u8,
    pub filter_h: [i8; 3],
    pub filter_v: [i8; 3],
    pub sgr_weights: [i8; 2],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Av1Filter {
    pub filter_y: [[[[u16; 2]; 3]; 32]; 2],
    pub filter_uv: [[[[u16; 2]; 2]; 32]; 2],
    pub cdef_idx: [i8; 4],
    pub noskip_mask: [[u16; 2]; 16],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Av1Restoration {
    pub lr: [[Av1RestorationUnit; 4]; 3],
}

// ---- src/looprestoration.h ----

pub type LrEdgeFlags = u32;

pub const LR_HAVE_LEFT: LrEdgeFlags = 1;
pub const LR_HAVE_RIGHT: LrEdgeFlags = 2;
pub const LR_HAVE_TOP: LrEdgeFlags = 4;
pub const LR_HAVE_BOTTOM: LrEdgeFlags = 8;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct LooprestorationParamsSgr {
    pub s0: u32,
    pub s1: u32,
    pub w0: i16,
    pub w1: i16,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub union LooprestorationParams {
    pub __dav1d_align_filter: [crate::platform::Align16; 0],

    pub filter: [[i16; 8]; 2],
    pub sgr: LooprestorationParamsSgr,
}

// ---- src/lr_apply.h ----

pub type LrRestorePlanes = u32;

pub const LR_RESTORE_Y: LrRestorePlanes = 1;
pub const LR_RESTORE_U: LrRestorePlanes = 2;
pub const LR_RESTORE_V: LrRestorePlanes = 4;

// ---- src/mem.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dMemPoolBuffer {
    pub next: *mut Dav1dMemPoolBuffer,
    pub size: usize,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dMemPool {
    pub lock: pthread_mutex_t,
    pub buf: *mut Dav1dMemPoolBuffer,
    pub ref_cnt: i32,
    pub end: i32,
}

// ---- src/msac.h ----

pub type ec_win = usize;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct MsacContext {
    pub buf_pos: *const u8,
    pub buf_end: *const u8,
    pub dif: ec_win,
    pub rng: u32,
    pub cnt: i32,
    pub allow_update_cdf: i32,
}

// ---- src/pal.h ----

pub type pal_idx_finish_fn =
    Option<unsafe extern "C" fn(*mut u8, *const u8, i32, i32, i32, i32) -> ()>;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dPalDSPContext {
    pub pal_idx_finish: pal_idx_finish_fn,
}

// ---- src/picture.h ----

pub type PictureFlags = u32;

pub const PICTURE_FLAG_NEW_SEQUENCE: PictureFlags = 1;
pub const PICTURE_FLAG_NEW_OP_PARAMS_INFO: PictureFlags = 2;
pub const PICTURE_FLAG_NEW_TEMPORAL_UNIT: PictureFlags = 4;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dThreadPicture {
    pub p: Dav1dPicture,
    pub visible: i32,
    pub showable: i32,
    pub flags: PictureFlags,
    pub progress: *mut atomic_uint,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct itut_t35_ctx_context {
    pub itut_t35: *mut Dav1dITUTT35,
    pub n_itut_t35: usize,
    pub ref_0: Dav1dRef,
}

// ---- src/recon.h ----

pub const DEBUG_B_PIXELS: i32 = 0;

pub type recon_b_intra_fn = Option<
    unsafe extern "C" fn(*mut Dav1dTaskContext, BlockSize, EdgeFlags, *const Av1Block) -> (),
>;

pub type recon_b_inter_fn =
    Option<unsafe extern "C" fn(*mut Dav1dTaskContext, BlockSize, *const Av1Block) -> i32>;

pub type filter_sbrow_fn = Option<unsafe extern "C" fn(*mut Dav1dFrameContext, i32) -> ()>;

pub type backup_ipred_edge_fn = Option<unsafe extern "C" fn(*mut Dav1dTaskContext) -> ()>;

pub type read_coef_blocks_fn =
    Option<unsafe extern "C" fn(*mut Dav1dTaskContext, BlockSize, *const Av1Block) -> ()>;

pub type copy_pal_block_fn =
    Option<unsafe extern "C" fn(*mut Dav1dTaskContext, i32, i32, i32, i32) -> ()>;

pub type read_pal_plane_fn =
    Option<unsafe extern "C" fn(*mut Dav1dTaskContext, *mut Av1Block, i32, i32, i32, i32) -> ()>;

pub type read_pal_uv_fn =
    Option<unsafe extern "C" fn(*mut Dav1dTaskContext, *mut Av1Block, i32, i32, i32) -> ()>;

// ---- src/refmvs.h ----

pub const INVALID_MV: u32 = 0x80008000 as u32;
pub const INVALID_REF2CUR: i32 = -32;

#[derive(Copy, Clone)]
#[repr(C, packed)]
pub struct refmvs_temporal_block {
    pub mv: mv,
    pub ref_0: u8,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub union refmvs_refpair {
    pub ref_0: [i8; 2],
    pub pair: u16,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub union refmvs_mvpair {
    pub mv: [mv; 2],
    pub n: u64,
}

#[derive(Copy, Clone)]
#[repr(C, packed(4))]
pub struct refmvs_block {
    pub mv: refmvs_mvpair,
    pub ref_0: refmvs_refpair,
    pub bs: u8,
    pub mf: u8,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct refmvs_frame {
    pub frm_hdr: *const Dav1dFrameHeader,
    pub iw4: i32,
    pub ih4: i32,
    pub iw8: i32,
    pub ih8: i32,
    pub sbsz: i32,
    pub use_ref_frame_mvs: i32,
    pub sign_bias: [u8; 7],
    pub mfmv_sign: [u8; 7],
    pub pocdiff: [i8; 7],
    pub mfmv_ref: [u8; 3],
    pub mfmv_ref2cur: [i8; 3],
    pub mfmv_ref2ref: [[u8; 7]; 3],
    pub n_mfmvs: i32,
    pub n_blocks: i32,
    pub rp: *mut refmvs_temporal_block,
    pub rp_ref: *const *mut refmvs_temporal_block,
    pub rp_proj: *mut refmvs_temporal_block,
    pub rp_stride: isize,
    pub r: *mut refmvs_block,
    pub n_tile_threads: i32,
    pub n_frame_threads: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct refmvs_tile_range {
    pub start: i32,
    pub end: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct refmvs_tile {
    pub rf: *const refmvs_frame,
    pub r: [*mut refmvs_block; 37],
    pub rp_proj: *mut refmvs_temporal_block,
    pub tile_col: refmvs_tile_range,
    pub tile_row: refmvs_tile_range,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct refmvs_candidate {
    pub mv: refmvs_mvpair,
    pub weight: i32,
}

pub type load_tmvs_fn =
    Option<unsafe extern "C" fn(*const refmvs_frame, i32, i32, i32, i32, i32) -> ()>;

pub type save_tmvs_fn = Option<
    unsafe extern "C" fn(
        *mut refmvs_temporal_block,
        isize,
        *const *mut refmvs_block,
        *const u8,
        i32,
        i32,
        i32,
        i32,
    ) -> (),
>;

pub type splat_mv_fn =
    Option<unsafe extern "C" fn(*mut *mut refmvs_block, *const refmvs_block, i32, i32, i32) -> ()>;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dRefmvsDSPContext {
    pub load_tmvs: load_tmvs_fn,
    pub save_tmvs: save_tmvs_fn,
    pub splat_mv: splat_mv_fn,
}

// ---- src/tables.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TxfmInfo {
    pub w: u8,
    pub h: u8,
    pub lw: u8,
    pub lh: u8,
    pub min: u8,
    pub max: u8,
    pub sub: u8,
    pub ctx: u8,
}

// ---- src/thread.h ----

pub const UINT_MAX: u32 = (i32::MAX as u32)
    .wrapping_mul(2 as u32)
    .wrapping_add(1 as u32);

// ---- src/thread_data.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct thread_data {
    pub thread: pthread_t,
    pub cond: pthread_cond_t,
    pub lock: pthread_mutex_t,
    pub inited: i32,
}

// ---- src/thread_task.h ----

pub const FRAME_ERROR: u32 = UINT_MAX.wrapping_sub(1 as u32);
pub const TILE_ERROR: i32 = i32::MAX - 1;

// ---- src/wedge.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dMasksOffsets {
    pub wedge: [[u16; 16]; 2],
    pub ii: [u16; 4],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dMasks {
    pub offsets: [[Dav1dMasksOffsets; 11]; 3],
    pub __dav1d_align_wedge_444_32x32: [crate::platform::Align64; 0],
    pub wedge_444_32x32: [u8; 16384],
    pub __dav1d_align_wedge_444_32x16: [crate::platform::Align64; 0],
    pub wedge_444_32x16: [u8; 8192],
    pub __dav1d_align_wedge_444_32x8: [crate::platform::Align64; 0],
    pub wedge_444_32x8: [u8; 4096],
    pub __dav1d_align_wedge_444_16x32: [crate::platform::Align64; 0],
    pub wedge_444_16x32: [u8; 8192],
    pub __dav1d_align_wedge_444_16x16: [crate::platform::Align64; 0],
    pub wedge_444_16x16: [u8; 4096],
    pub __dav1d_align_wedge_444_16x8: [crate::platform::Align64; 0],
    pub wedge_444_16x8: [u8; 2048],
    pub __dav1d_align_wedge_444_8x32: [crate::platform::Align64; 0],
    pub wedge_444_8x32: [u8; 4096],
    pub __dav1d_align_wedge_444_8x16: [crate::platform::Align64; 0],
    pub wedge_444_8x16: [u8; 2048],
    pub __dav1d_align_wedge_444_8x8: [crate::platform::Align64; 0],
    pub wedge_444_8x8: [u8; 1024],
    pub __dav1d_align_wedge_422_16x32: [crate::platform::Align64; 0],
    pub wedge_422_16x32: [u8; 16384],
    pub __dav1d_align_wedge_422_16x16: [crate::platform::Align64; 0],
    pub wedge_422_16x16: [u8; 8192],
    pub __dav1d_align_wedge_422_16x8: [crate::platform::Align64; 0],
    pub wedge_422_16x8: [u8; 4096],
    pub __dav1d_align_wedge_422_8x32: [crate::platform::Align64; 0],
    pub wedge_422_8x32: [u8; 8192],
    pub __dav1d_align_wedge_422_8x16: [crate::platform::Align64; 0],
    pub wedge_422_8x16: [u8; 4096],
    pub __dav1d_align_wedge_422_8x8: [crate::platform::Align64; 0],
    pub wedge_422_8x8: [u8; 2048],
    pub __dav1d_align_wedge_422_4x32: [crate::platform::Align64; 0],
    pub wedge_422_4x32: [u8; 4096],
    pub __dav1d_align_wedge_422_4x16: [crate::platform::Align64; 0],
    pub wedge_422_4x16: [u8; 2048],
    pub __dav1d_align_wedge_422_4x8: [crate::platform::Align64; 0],
    pub wedge_422_4x8: [u8; 1024],
    pub __dav1d_align_wedge_420_16x16: [crate::platform::Align64; 0],
    pub wedge_420_16x16: [u8; 8192],
    pub __dav1d_align_wedge_420_16x8: [crate::platform::Align64; 0],
    pub wedge_420_16x8: [u8; 4096],
    pub __dav1d_align_wedge_420_16x4: [crate::platform::Align64; 0],
    pub wedge_420_16x4: [u8; 2048],
    pub __dav1d_align_wedge_420_8x16: [crate::platform::Align64; 0],
    pub wedge_420_8x16: [u8; 4096],
    pub __dav1d_align_wedge_420_8x8: [crate::platform::Align64; 0],
    pub wedge_420_8x8: [u8; 2048],
    pub __dav1d_align_wedge_420_8x4: [crate::platform::Align64; 0],
    pub wedge_420_8x4: [u8; 1024],
    pub __dav1d_align_wedge_420_4x16: [crate::platform::Align64; 0],
    pub wedge_420_4x16: [u8; 2048],
    pub __dav1d_align_wedge_420_4x8: [crate::platform::Align64; 0],
    pub wedge_420_4x8: [u8; 1024],
    pub __dav1d_align_wedge_420_4x4: [crate::platform::Align64; 0],
    pub wedge_420_4x4: [u8; 512],
    pub __dav1d_align_ii_dc: [crate::platform::Align64; 0],
    pub ii_dc: [u8; 1024],
    pub __dav1d_align_ii_nondc_32x32: [crate::platform::Align64; 0],
    pub ii_nondc_32x32: [u8; 3072],
    pub __dav1d_align_ii_nondc_16x32: [crate::platform::Align64; 0],
    pub ii_nondc_16x32: [u8; 1536],
    pub __dav1d_align_ii_nondc_16x16: [crate::platform::Align64; 0],
    pub ii_nondc_16x16: [u8; 768],
    pub __dav1d_align_ii_nondc_8x32: [crate::platform::Align64; 0],
    pub ii_nondc_8x32: [u8; 768],
    pub __dav1d_align_ii_nondc_8x16: [crate::platform::Align64; 0],
    pub ii_nondc_8x16: [u8; 384],
    pub __dav1d_align_ii_nondc_8x8: [crate::platform::Align64; 0],
    pub ii_nondc_8x8: [u8; 192],
    pub __dav1d_align_ii_nondc_4x16: [crate::platform::Align64; 0],
    pub ii_nondc_4x16: [u8; 192],
    pub __dav1d_align_ii_nondc_4x8: [crate::platform::Align32; 0],
    pub ii_nondc_4x8: [u8; 96],
    pub __dav1d_align_ii_nondc_4x4: [crate::platform::Align16; 0],
    pub ii_nondc_4x4: [u8; 48],
}
