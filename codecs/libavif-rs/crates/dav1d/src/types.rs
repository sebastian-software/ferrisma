// Copyright © 2018-2024, VideoLAN and dav1d authors
// Copyright © 2018-2024, Two Orioles, LLC
// All rights reserved. BSD-2-Clause; see LICENSES/ in this crate.

//! The types and constants that the dav1d modules share.
//!
//! They follow the public and internal headers of the pinned original, in the
//! order of those headers. What depends on the size of a pixel is in
//! `b8/types.rs` and `b16/types.rs`; the original compiles the same headers
//! once per bit depth.

#![warn(unsafe_op_in_unsafe_fn)]
#![deny(clippy::undocumented_unsafe_blocks)]

pub(crate) use crate::common::mem::{HeaderPool, MemPool};
pub(crate) use crate::common::r#ref::Dav1dRef;
pub(crate) use crate::common::refmvs::{RefMvsFrame, RefMvsTile};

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

/// The timestamp of data without one
pub const NO_TIMESTAMP: i64 = i64::MIN;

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

#[derive(Clone)]
pub struct Dav1dPicture {
    pub seq_hdr: *mut Dav1dSequenceHeader,
    pub frame_hdr: *mut Dav1dFrameHeader,
    pub data: [*mut core::ffi::c_void; 3],
    pub stride: [isize; 2],
    pub p: Dav1dPictureParameters,
    pub timestamp: i64,
    pub content_light: *mut Dav1dContentLightLevel,
    pub mastering_display: *mut Dav1dMasteringDisplay,
    pub frame_hdr_ref: Option<Dav1dRef>,
    pub seq_hdr_ref: Option<Dav1dRef>,
    pub content_light_ref: Option<Dav1dRef>,
    pub mastering_display_ref: Option<Dav1dRef>,
    pub itut_t35_ref: Option<Dav1dRef>,
    pub ref_0: Option<Dav1dRef>,
}

// ---- include/dav1d/data.h ----

#[derive(Clone)]
pub struct Dav1dData {
    pub data: *const u8,
    pub sz: usize,
    pub ref_0: Option<Dav1dRef>,
    pub timestamp: i64,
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

pub const DAV1D_TX_LARGEST: Dav1dTxfmMode = 1;
pub const DAV1D_TX_SWITCHABLE: Dav1dTxfmMode = 2;

pub type Dav1dFilterMode = u32;

pub const DAV1D_FILTER_8TAP_REGULAR: Dav1dFilterMode = 0;
pub const DAV1D_FILTER_8TAP_SMOOTH: Dav1dFilterMode = 1;
pub const DAV1D_FILTER_8TAP_SHARP: Dav1dFilterMode = 2;
pub const DAV1D_N_SWITCHABLE_FILTERS: Dav1dFilterMode = 3;
pub const DAV1D_FILTER_SWITCHABLE: Dav1dFilterMode = 4;

pub type Dav1dAdaptiveBoolean = u32;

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

#[derive(Copy, Clone, Default)]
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

impl Default for Dav1dWarpedMotionParamsUnion {
    fn default() -> Self {
        Self { abcd: [0; 4] }
    }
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

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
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

pub type Dav1dTransferCharacteristics = u32;

pub const DAV1D_TRC_UNKNOWN: Dav1dTransferCharacteristics = 2;
pub const DAV1D_TRC_SRGB: Dav1dTransferCharacteristics = 13;

pub type Dav1dMatrixCoefficients = u32;

pub const DAV1D_MC_IDENTITY: Dav1dMatrixCoefficients = 0;
pub const DAV1D_MC_UNKNOWN: Dav1dMatrixCoefficients = 2;

pub type Dav1dChromaSamplePosition = u32;

pub const DAV1D_CHR_UNKNOWN: Dav1dChromaSamplePosition = 0;

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct Dav1dContentLightLevel {
    pub max_content_light_level: u16,
    pub max_frame_average_light_level: u16,
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct Dav1dMasteringDisplay {
    pub primaries: [[u16; 2]; 3],
    pub white_point: [u16; 2],
    pub max_luminance: u32,
    pub min_luminance: u32,
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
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

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct Dav1dSequenceHeaderOperatingParameterInfo {
    pub decoder_buffer_delay: u32,
    pub encoder_buffer_delay: u32,
    pub low_delay_mode: u8,
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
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

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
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

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct Dav1dSegmentationDataSet {
    pub d: [Dav1dSegmentationData; 8],
    pub preskip: u8,
    pub last_active_segid: i8,
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct Dav1dLoopfilterModeRefDeltas {
    pub mode_delta: [i8; 2],
    pub ref_delta: [i8; 8],
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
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

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct Dav1dFrameHeaderOperatingPoint {
    pub buffer_removal_time: u32,
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct Dav1dFrameHeaderDeltaLf {
    pub present: u8,
    pub res_log2: u8,
    pub multi: u8,
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct Dav1dFrameHeaderDeltaQ {
    pub present: u8,
    pub res_log2: u8,
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct Dav1dFrameHeaderRestoration {
    pub type_0: [Dav1dRestorationType; 3],
    pub unit_size: [u8; 2],
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct Dav1dFrameHeaderCdef {
    pub damping: u8,
    pub n_bits: u8,
    pub y_strength: [u8; 8],
    pub uv_strength: [u8; 8],
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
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

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct Dav1dFrameHeaderDelta {
    pub q: Dav1dFrameHeaderDeltaQ,
    pub lf: Dav1dFrameHeaderDeltaLf,
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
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

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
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

impl Default for Dav1dFrameHeaderTiling {
    fn default() -> Self {
        Self {
            uniform: 0,
            n_bytes: 0,
            min_log2_cols: 0,
            max_log2_cols: 0,
            log2_cols: 0,
            cols: 0,
            min_log2_rows: 0,
            max_log2_rows: 0,
            log2_rows: 0,
            rows: 0,
            col_start_sb: [0; 65],
            row_start_sb: [0; 65],
            update: 0,
        }
    }
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct Dav1dFrameHeaderSuperRes {
    pub width_scale_denominator: u8,
    pub enabled: u8,
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct Dav1dFrameHeaderFilmGrain {
    pub data: Dav1dFilmGrainData,
    pub present: u8,
    pub update: u8,
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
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

#[derive(Clone)]
pub struct Dav1dContextRef {
    pub p: Dav1dThreadPicture,
    pub segmap: Option<Dav1dRef>,
    pub refmvs: Option<Dav1dRef>,
    pub refpoc: [u8; 7],
}

#[repr(C)]
pub struct Dav1dContext {
    pub fc: *mut Dav1dFrameContext,
    pub tc: *mut Dav1dTaskContext,
    pub n_tc: u32,
    pub tile: Option<Vec<Dav1dTileGroup>>,
    pub n_tiles: i32,
    pub seq_hdr_pool: Option<HeaderPool<Dav1dSequenceHeader>>,
    pub seq_hdr_ref: Option<Dav1dRef>,
    pub seq_hdr: *mut Dav1dSequenceHeader,
    pub frame_hdr_pool: Option<HeaderPool<Dav1dFrameHeader>>,
    pub frame_hdr_ref: Option<Dav1dRef>,
    pub frame_hdr: *mut Dav1dFrameHeader,
    pub content_light_ref: Option<Dav1dRef>,
    pub content_light: *mut Dav1dContentLightLevel,
    pub mastering_display_ref: Option<Dav1dRef>,
    pub mastering_display: *mut Dav1dMasteringDisplay,
    pub itut_t35_ref: Option<Dav1dRef>,
    pub in_0: Dav1dData,
    pub out: Dav1dThreadPicture,
    pub cache: Dav1dThreadPicture,
    pub flush: core::sync::atomic::AtomicBool,
    pub task_thread: TaskThreadData,
    pub workers: Vec<std::thread::JoinHandle<()>>,
    pub segmap_pool: Option<MemPool>,
    pub refmvs_pool: Option<MemPool>,
    pub refs: [Dav1dContextRef; 8],
    pub cdf_pool: Option<crate::common::cdf::CdfPool>,
    pub cdf: [crate::common::cdf::CdfThreadContext; 8],
    pub dsp: [Dav1dDSPTables; 3],
    pub pal_dsp: Dav1dPalDSPContext,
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
    pub frame_flags: PictureFlags,
    pub event_flags: Dav1dEventFlags,
    pub cached_error_timestamp: i64,
    pub cached_error: i32,
    pub logger: Option<crate::decoder::Logger>,
    pub picture_pool: Option<MemPool>,
}

pub const DAV1D_MAX_THREADS: i32 = 256;

pub type Dav1dInloopFilterType = u32;

pub const DAV1D_INLOOPFILTER_NONE: Dav1dInloopFilterType = 0;
pub const DAV1D_INLOOPFILTER_DEBLOCK: Dav1dInloopFilterType = 1;
pub const DAV1D_INLOOPFILTER_CDEF: Dav1dInloopFilterType = 2;
pub const DAV1D_INLOOPFILTER_RESTORATION: Dav1dInloopFilterType = 4;

pub type Dav1dDecodeFrameType = u32;

pub const DAV1D_DECODEFRAMETYPE_ALL: Dav1dDecodeFrameType = 0;
pub const DAV1D_DECODEFRAMETYPE_REFERENCE: Dav1dDecodeFrameType = 1;
pub const DAV1D_DECODEFRAMETYPE_INTRA: Dav1dDecodeFrameType = 2;
pub const DAV1D_DECODEFRAMETYPE_KEY: Dav1dDecodeFrameType = 3;

pub type Dav1dEventFlags = u32;

pub const DAV1D_EVENT_FLAG_NEW_SEQUENCE: Dav1dEventFlags = 1;
pub const DAV1D_EVENT_FLAG_NEW_OP_PARAMS_INFO: Dav1dEventFlags = 2;

// ---- include/common/bitdepth.h ----

pub const BITDEPTH_MAX: i32 = 0xff;

// ---- include/dav1d/version.h ----

// ---- src/cdef.h ----

pub type CdefEdgeFlags = u32;

pub const CDEF_HAVE_LEFT: CdefEdgeFlags = 1;
pub const CDEF_HAVE_RIGHT: CdefEdgeFlags = 2;
pub const CDEF_HAVE_TOP: CdefEdgeFlags = 4;
pub const CDEF_HAVE_BOTTOM: CdefEdgeFlags = 8;

// ---- src/cdf.h ----

pub const N_INTRA_PRED_MODES: IntraPredMode = 13;
pub const N_UV_INTRA_PRED_MODES: IntraPredMode = 14;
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

pub(crate) use crate::common::cdf::CdfThreadContext;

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

// ---- src/internal.h ----

pub struct Dav1dFrameContextTaskThread {
    pub cond: std::sync::Condvar,
    pub ttd: *const TaskThreadData,
    pub done: core::sync::atomic::AtomicBool,
    pub retval: core::sync::atomic::AtomicI32,
    pub update_set: core::sync::atomic::AtomicBool,
    pub error: core::sync::atomic::AtomicI32,
    pub task_counter: core::sync::atomic::AtomicI32,
    pub pending_merge: core::sync::atomic::AtomicBool,
    pub pending_tasks: std::sync::Mutex<Vec<Dav1dTask>>,
}

impl Dav1dFrameContextTaskThread {
    pub(crate) fn new() -> Self {
        Self {
            cond: std::sync::Condvar::new(),
            ttd: core::ptr::null(),
            done: core::sync::atomic::AtomicBool::new(false),
            retval: core::sync::atomic::AtomicI32::new(0),
            update_set: core::sync::atomic::AtomicBool::new(false),
            error: core::sync::atomic::AtomicI32::new(0),
            task_counter: core::sync::atomic::AtomicI32::new(0),
            pending_merge: core::sync::atomic::AtomicBool::new(false),
            pending_tasks: std::sync::Mutex::new(Vec::new()),
        }
    }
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

pub struct Dav1dFrameContextFrameThread {
    pub next_tile_row: i32,
    pub deblock_progress: core::sync::atomic::AtomicI32,
    pub frame_progress: Vec<core::sync::atomic::AtomicU32>,
    pub copy_lpf_progress: Vec<core::sync::atomic::AtomicU32>,
}

impl Dav1dFrameContextFrameThread {
    pub(crate) fn new() -> Self {
        Self {
            next_tile_row: 0,
            deblock_progress: core::sync::atomic::AtomicI32::new(0),
            frame_progress: Vec::new(),
            copy_lpf_progress: Vec::new(),
        }
    }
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
    pub copy_pal_block_y: copy_pal_block_fn,
    pub copy_pal_block_uv: copy_pal_block_fn,
    pub read_pal_plane: read_pal_plane_fn,
    pub read_pal_uv: read_pal_uv_fn,
}

#[repr(C)]
pub struct Dav1dFrameContext {
    pub seq_hdr_ref: Option<Dav1dRef>,
    pub seq_hdr: *mut Dav1dSequenceHeader,
    pub frame_hdr_ref: Option<Dav1dRef>,
    pub frame_hdr: *mut Dav1dFrameHeader,
    pub refp: [Dav1dThreadPicture; 7],
    pub cur: Dav1dPicture,
    pub sr_cur: Dav1dThreadPicture,
    pub mvs_ref: Option<Dav1dRef>,
    pub ref_mvs_ref: [Option<Dav1dRef>; 7],
    pub cur_segmap_ref: Option<Dav1dRef>,
    pub prev_segmap_ref: Option<Dav1dRef>,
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
    pub qm: [[Option<&'static [u8]>; 3]; 19],
    pub a: *mut BlockContext,
    pub a_sz: i32,
    pub rf: RefMvsFrame,
    pub jnt_weights: [[u8; 7]; 7],
    pub bitdepth_max: i32,
    pub frame_thread: Dav1dFrameContextFrameThread,
    pub lf: Dav1dFrameContextLf,
    pub task_thread: Dav1dFrameContextTaskThread,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub union Dav1dTileStateLastDeltaLf {
    pub i8_0: [i8; 4],
    pub u32_0: u32,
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

#[repr(C)]
pub struct Dav1dTileState {
    pub cdf: CdfContext,
    pub msac: MsacContext,
    pub tiling: Dav1dTileStateTiling,
    pub progress: core::sync::atomic::AtomicI32,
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
    pub rt: RefMvsTile,
    pub c2rust_unnamed: Dav1dTaskContextCoefs,
    pub c2rust_unnamed_0: Dav1dTaskContextPalettes,
    pub pal_sz_uv: [[u8; 32]; 2],
    pub scratch: Dav1dTaskContextScratch,
    pub warpmv: Dav1dWarpedMotionParams,
    pub lf_mask: *mut Av1Filter,
    pub top_pre_cdef_toggle: i32,
    pub cur_sb_cdef_idx_ptr: *mut i8,
    pub tl_4x4_filter: Filter2d,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Dav1dTask {
    pub type_0: TaskType,
    pub sby: i32,
    pub recon_progress: i32,
    pub deblock_progress: i32,
    pub tile_idx: u32,
}

#[derive(Clone)]
pub struct Dav1dTileGroup {
    pub data: Dav1dData,
    pub start: i32,
    pub end: i32,
}

pub type TaskType = u32;

pub const DAV1D_TASK_TYPE_TILE_RECONSTRUCTION: TaskType = 4;
pub const DAV1D_TASK_TYPE_DEBLOCK_COLS: TaskType = 5;
pub const DAV1D_TASK_TYPE_DEBLOCK_ROWS: TaskType = 6;
pub const DAV1D_TASK_TYPE_CDEF: TaskType = 7;
pub const DAV1D_TASK_TYPE_SUPER_RESOLUTION: TaskType = 8;
pub const DAV1D_TASK_TYPE_RECONSTRUCTION_PROGRESS: TaskType = 10;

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

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum DelayedFgStage {
    Prep,
    Apply,
}

/// Scheduler state shared between worker threads and the decoder owner,
/// protected by [`TaskThreadData::state`].
pub struct SchedulerState {
    pub ready: Vec<Dav1dTask>,
    pub drain_scratch: Vec<Dav1dTask>,
    pub scan_cursor: usize,
    pub die: bool,
    pub worker_panicked: bool,
    pub live_workers: usize,
    pub flushed_workers: usize,
    pub delayed_fg_exec: bool,
    pub delayed_fg_finished: bool,
    pub delayed_fg_stage: DelayedFgStage,
    pub delayed_fg_in: *const Dav1dPicture,
    pub delayed_fg_out: *mut Dav1dPicture,
    #[cfg(test)]
    pub(crate) test_panic_on_task: bool,
}

// SAFETY: `delayed_fg_in` and `delayed_fg_out` point to live `Dav1dPicture`s
// owned by the caller for the duration of `dav1d_task_delayed_fg`, while the
// caller blocks on `delayed_fg_cond`.
unsafe impl Send for SchedulerState {}

impl SchedulerState {
    pub(crate) fn new() -> Self {
        Self {
            ready: Vec::new(),
            drain_scratch: Vec::new(),
            scan_cursor: 0,
            die: false,
            worker_panicked: false,
            live_workers: 0,
            flushed_workers: 0,
            delayed_fg_exec: false,
            delayed_fg_finished: false,
            delayed_fg_stage: DelayedFgStage::Prep,
            delayed_fg_in: core::ptr::null(),
            delayed_fg_out: core::ptr::null_mut(),
            #[cfg(test)]
            test_panic_on_task: false,
        }
    }
}

#[repr(C)]
pub struct TaskThreadData {
    pub state: std::sync::Mutex<SchedulerState>,
    pub cond: std::sync::Condvar,
    pub flushed_cond: std::sync::Condvar,
    pub delayed_fg_cond: std::sync::Condvar,
    pub needs_rescan: core::sync::atomic::AtomicBool,
    pub cond_signaled: core::sync::atomic::AtomicBool,
    pub delayed_fg_progress: [core::sync::atomic::AtomicI32; 2],
    pub delayed_fg_tables: core::cell::UnsafeCell<TaskThreadDataDelayedFgTables>,
}

// SAFETY: `TaskThreadData` synchronizes `state` via `Mutex`, progress/wakeup
// flags via atomics, and `delayed_fg_tables` via `state` lock release/acquire
// handoff between `Prep` and `Apply` phases.
unsafe impl Sync for TaskThreadData {}

impl TaskThreadData {
    /// Initializes all Rust-owned fields of a freshly zero-allocated [`TaskThreadData`]
    /// in place without placing the ~49 KiB `delayed_fg_tables` union on the stack.
    ///
    /// # Safety
    /// `ptr` must point to valid, aligned, writable memory of size `size_of::<Self>()`
    /// whose `delayed_fg_tables` bytes are already zero-initialized.
    pub(crate) unsafe fn init_in_place(ptr: *mut Self) {
        // SAFETY: caller guarantees `ptr` is valid, aligned, writable, and zeroed.
        unsafe {
            (&raw mut (*ptr).state).write(std::sync::Mutex::new(SchedulerState::new()));
            (&raw mut (*ptr).cond).write(std::sync::Condvar::new());
            (&raw mut (*ptr).flushed_cond).write(std::sync::Condvar::new());
            (&raw mut (*ptr).delayed_fg_cond).write(std::sync::Condvar::new());
            (&raw mut (*ptr).needs_rescan).write(core::sync::atomic::AtomicBool::new(false));
            (&raw mut (*ptr).cond_signaled).write(core::sync::atomic::AtomicBool::new(false));
            (&raw mut (*ptr).delayed_fg_progress).write([
                core::sync::atomic::AtomicI32::new(0),
                core::sync::atomic::AtomicI32::new(0),
            ]);
        }
    }
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct ScalableMotionParams {
    pub scale: i32,
    pub step: i32,
}

pub const N_RECT_TX_SIZES: RectTxfmSize = 19;

// ---- src/intra_edge.h ----

pub type EdgeFlags = u32;

pub const EDGE_I444_TOP_HAS_RIGHT: EdgeFlags = 1;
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

pub const DC_128_PRED: IntraPredMode = 5;

// ---- src/ipred_prepare.h ----

pub const ANGLE_SMOOTH_EDGE_FLAG: i32 = 512;
pub const SMOOTH_PRED: IntraPredMode = 9;
pub const SMOOTH_H_PRED: IntraPredMode = 11;
pub const SMOOTH_V_PRED: IntraPredMode = 10;

// ---- src/itx.h ----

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
pub const HOR_DOWN_PRED: IntraPredMode = 6;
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

pub type MVJoint = u32;

pub const MV_JOINT_H: MVJoint = 1;
pub const MV_JOINT_V: MVJoint = 2;

pub type InterPredMode = u32;

pub const NEARESTMV: InterPredMode = 0;
pub const NEARMV: InterPredMode = 1;
pub const GLOBALMV: InterPredMode = 2;
pub const NEWMV: InterPredMode = 3;

pub type DRL_PROXIMITY = u32;

pub const NEAREST_DRL: DRL_PROXIMITY = 0;
pub const NEARER_DRL: DRL_PROXIMITY = 1;
pub const NEAR_DRL: DRL_PROXIMITY = 2;
pub const NEARISH_DRL: DRL_PROXIMITY = 3;

pub type CompInterPredMode = u32;

pub const NEARESTMV_NEARESTMV: CompInterPredMode = 0;
pub const GLOBALMV_GLOBALMV: CompInterPredMode = 6;
pub const NEWMV_NEWMV: CompInterPredMode = 7;

pub type CompInterType = u32;

pub const COMP_INTER_WEIGHTED_AVG: CompInterType = 1;
pub const COMP_INTER_WEDGE: CompInterType = 4;

pub type InterIntraType = u32;

pub const INTER_INTRA_NONE: InterIntraType = 0;
pub const INTER_INTRA_BLEND: InterIntraType = 1;
pub const INTER_INTRA_WEDGE: InterIntraType = 2;

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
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

impl mv {
    pub const ZERO: Self = Self { n: 0 };
    pub const INVALID: Self = Self { n: INVALID_MV };

    #[inline(always)]
    pub const fn yx(y: i16, x: i16) -> Self {
        Self {
            c2rust_unnamed: mv_yx { y, x },
        }
    }

    #[inline(always)]
    pub const fn from_n(n: u32) -> Self {
        Self { n }
    }

    #[inline(always)]
    pub const fn to_yx(self) -> mv_yx {
        // SAFETY: `mv_yx` (`{ y: i16, x: i16 }`) and `n: u32` are both 4-byte POD types.
        unsafe { self.c2rust_unnamed }
    }

    #[inline(always)]
    pub const fn to_n(self) -> u32 {
        // SAFETY: `mv_yx` (`{ y: i16, x: i16 }`) and `n: u32` are both 4-byte POD types.
        unsafe { self.n }
    }

    #[inline(always)]
    pub const fn y(self) -> i16 {
        self.to_yx().y
    }

    #[inline(always)]
    pub const fn x(self) -> i16 {
        self.to_yx().x
    }
}

impl Default for mv {
    #[inline(always)]
    fn default() -> Self {
        Self::ZERO
    }
}

impl PartialEq for mv {
    #[inline(always)]
    fn eq(&self, other: &Self) -> bool {
        self.to_n() == other.to_n()
    }
}

impl Eq for mv {}

impl core::fmt::Debug for mv {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        self.to_yx().fmt(f)
    }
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

pub(crate) use crate::simd::Msac;

#[cfg(test)]
impl MsacContext {
    pub(crate) const ZEROED: Self = Self {
        buf_pos: core::ptr::null(),
        buf_end: core::ptr::null(),
        dif: 0,
        rng: 0,
        cnt: 0,
        allow_update_cdf: 0,
    };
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

#[derive(Clone)]
pub struct Dav1dThreadPicture {
    pub p: Dav1dPicture,
    pub visible: i32,
    pub showable: i32,
    pub flags: PictureFlags,
}

// ---- src/recon.h ----

pub type recon_b_intra_fn = Option<
    unsafe extern "C" fn(*mut Dav1dTaskContext, BlockSize, EdgeFlags, *const Av1Block) -> (),
>;

pub type recon_b_inter_fn =
    Option<unsafe extern "C" fn(*mut Dav1dTaskContext, BlockSize, *const Av1Block) -> i32>;

pub type filter_sbrow_fn = Option<unsafe extern "C" fn(*mut Dav1dFrameContext, i32) -> ()>;

pub type backup_ipred_edge_fn = Option<unsafe extern "C" fn(*mut Dav1dTaskContext) -> ()>;

pub type copy_pal_block_fn =
    Option<unsafe extern "C" fn(*mut Dav1dTaskContext, i32, i32, i32, i32) -> ()>;

pub type read_pal_plane_fn =
    Option<unsafe extern "C" fn(*mut Dav1dTaskContext, *mut Av1Block, i32, i32, i32, i32) -> ()>;

pub type read_pal_uv_fn =
    Option<unsafe extern "C" fn(*mut Dav1dTaskContext, *mut Av1Block, i32, i32, i32) -> ()>;

// ---- src/refmvs.h ----

pub const INVALID_MV: u32 = 0x80008000;
pub const INVALID_REF2CUR: i32 = -32;

#[derive(Copy, Clone)]
#[repr(C, packed)]
pub struct refmvs_temporal_block {
    pub mv: mv,
    pub ref_0: u8,
}

impl refmvs_temporal_block {
    pub const ZERO: Self = Self {
        mv: mv::ZERO,
        ref_0: 0,
    };

    #[inline(always)]
    pub const fn to_bytes(self) -> [u8; 5] {
        let [b0, b1, b2, b3] = self.mv.to_n().to_ne_bytes();
        [b0, b1, b2, b3, self.ref_0]
    }

    #[inline(always)]
    pub const fn from_bytes(bytes: [u8; 5]) -> Self {
        Self {
            mv: mv::from_n(u32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])),
            ref_0: bytes[4],
        }
    }
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct refmvs_refpair {
    pub ref_0: [i8; 2],
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct refmvs_mvpair {
    pub mv: [mv; 2],
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct refmvs_block {
    pub mv: refmvs_mvpair,
    pub ref_0: refmvs_refpair,
    pub bs: u8,
    pub mf: u8,
}

impl refmvs_block {
    #[inline(always)]
    pub const fn to_u32_words(self) -> [u32; 3] {
        let tail = u32::from_ne_bytes([
            self.ref_0.ref_0[0] as u8,
            self.ref_0.ref_0[1] as u8,
            self.bs,
            self.mf,
        ]);
        [self.mv.mv[0].to_n(), self.mv.mv[1].to_n(), tail]
    }

    #[inline(always)]
    pub const fn from_u32_words(words: [u32; 3]) -> Self {
        let [r0, r1, bs, mf] = words[2].to_ne_bytes();
        Self {
            mv: refmvs_mvpair {
                mv: [mv::from_n(words[0]), mv::from_n(words[1])],
            },
            ref_0: refmvs_refpair {
                ref_0: [r0 as i8, r1 as i8],
            },
            bs,
            mf,
        }
    }
}

const _: () = assert!(
    core::mem::size_of::<mv>() == 4
        && core::mem::align_of::<mv>() == 4
        && core::mem::size_of::<refmvs_temporal_block>() == 5
        && core::mem::align_of::<refmvs_temporal_block>() == 1
        && core::mem::size_of::<refmvs_refpair>() == 2
        && core::mem::size_of::<refmvs_mvpair>() == 8
        && core::mem::size_of::<refmvs_block>() == 12
        && core::mem::align_of::<refmvs_block>() == 4
);

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct refmvs_tile_range {
    pub start: i32,
    pub end: i32,
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[repr(C, align(8))]
pub struct refmvs_candidate {
    pub mv: refmvs_mvpair,
    pub weight: i32,
}

const _: () = assert!(
    core::mem::size_of::<refmvs_candidate>() == 16
        && core::mem::align_of::<refmvs_candidate>() == 8
);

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

// ---- src/thread_task.h ----

pub const TILE_ERROR: i32 = i32::MAX - 1;
