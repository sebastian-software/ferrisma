// The functions of the original export lists and the types of its headers.
// Public pointers, ownership, callbacks, and bounds follow the original headers.

#![forbid(unsafe_code)]

pub use crate::aom::aom_codec::{
    aom_codec_control, aom_codec_destroy, aom_codec_err_to_string, aom_codec_error,
    aom_codec_error_detail, aom_codec_get_caps, aom_codec_iface_name, aom_codec_set_option,
    aom_codec_version, aom_codec_version_extra_str, aom_codec_version_str, aom_obu_type_to_string,
};
#[cfg(feature = "decode")]
pub use crate::aom::aom_decoder::{
    aom_codec_dec_init_ver, aom_codec_decode, aom_codec_get_frame, aom_codec_get_stream_info,
    aom_codec_peek_stream_info, aom_codec_set_frame_buffer_functions,
};
#[cfg(feature = "encode")]
pub use crate::aom::aom_encoder::{
    aom_codec_enc_config_default, aom_codec_enc_config_set, aom_codec_enc_init_ver,
    aom_codec_encode, aom_codec_get_cx_data, aom_codec_get_global_headers,
    aom_codec_get_preview_frame, aom_codec_set_cx_data_buf,
};
pub use crate::aom::aom_image::{
    aom_img_add_metadata, aom_img_alloc, aom_img_alloc_with_border, aom_img_flip, aom_img_free,
    aom_img_get_metadata, aom_img_metadata_alloc, aom_img_metadata_free, aom_img_num_metadata,
    aom_img_plane_height, aom_img_plane_width, aom_img_remove_metadata, aom_img_set_rect,
    aom_img_wrap,
};
pub use crate::aom::aom_integer::{
    aom_uleb_decode, aom_uleb_encode, aom_uleb_encode_fixed_size, aom_uleb_size_in_bytes,
};
pub use crate::aom_dsp::bitreader_buffer::{
    aom_rb_bytes_read, aom_rb_read_bit, aom_rb_read_literal, aom_rb_read_unsigned_literal,
    aom_rb_read_uvlc,
};
#[cfg(feature = "encode")]
pub use crate::av1::av1_cx_iface::{aom_codec_av1_cx, aom_codec_av1_cx_algo};
#[cfg(feature = "decode")]
pub use crate::av1::av1_dx_iface::{aom_codec_av1_dx, aom_codec_av1_dx_algo};
pub use crate::av1::common::obu_util::{aom_read_obu_header, aom_read_obu_header_and_size};
pub use crate::generated::config::aom_config::aom_codec_build_config;
pub use crate::types::*;

// The original defines these as macros; the API gives them the types of the
// parameters and fields they are used with.
pub const AOM_CODEC_CAP_DECODER: aom_codec_caps_t = 1;
pub const AOM_CODEC_CAP_ENCODER: aom_codec_caps_t = 2;
pub const AOM_CODEC_CAP_EXTERNAL_FRAME_BUFFER: aom_codec_caps_t = 2097152;
pub const AOM_CODEC_CAP_HIGHBITDEPTH: aom_codec_caps_t = 262144;
pub const AOM_CODEC_CAP_PSNR: aom_codec_caps_t = 65536;
pub const AOM_CODEC_USE_HIGHBITDEPTH: aom_codec_flags_t = 262144;
pub const AOM_CODEC_USE_PSNR: aom_codec_flags_t = 65536;
pub const AOM_EFLAG_CALCULATE_PSNR: aom_enc_frame_flags_t = 2;
pub const AOM_EFLAG_ERROR_RESILIENT: aom_enc_frame_flags_t = 268435456;
pub const AOM_EFLAG_FORCE_KF: aom_enc_frame_flags_t = 1;
pub const AOM_EFLAG_FREEZE_INTERNAL_STATE: aom_enc_frame_flags_t = 4;
pub const AOM_EFLAG_NO_REF_ARF: aom_enc_frame_flags_t = 1048576;
pub const AOM_EFLAG_NO_REF_ARF2: aom_enc_frame_flags_t = 4194304;
pub const AOM_EFLAG_NO_REF_BWD: aom_enc_frame_flags_t = 2097152;
pub const AOM_EFLAG_NO_REF_FRAME_MVS: aom_enc_frame_flags_t = 134217728;
pub const AOM_EFLAG_NO_REF_GF: aom_enc_frame_flags_t = 524288;
pub const AOM_EFLAG_NO_REF_LAST: aom_enc_frame_flags_t = 65536;
pub const AOM_EFLAG_NO_REF_LAST2: aom_enc_frame_flags_t = 131072;
pub const AOM_EFLAG_NO_REF_LAST3: aom_enc_frame_flags_t = 262144;
pub const AOM_EFLAG_NO_UPD_ARF: aom_enc_frame_flags_t = 33554432;
pub const AOM_EFLAG_NO_UPD_ENTROPY: aom_enc_frame_flags_t = 67108864;
pub const AOM_EFLAG_NO_UPD_GF: aom_enc_frame_flags_t = 16777216;
pub const AOM_EFLAG_NO_UPD_LAST: aom_enc_frame_flags_t = 8388608;
pub const AOM_EFLAG_SET_PRIMARY_REF_NONE: aom_enc_frame_flags_t = 1073741824;
pub const AOM_EFLAG_SET_S_FRAME: aom_enc_frame_flags_t = 536870912;
pub const AOM_FRAME_IS_DELAYED_RANDOM_ACCESS_POINT: aom_codec_frame_flags_t = 128;
pub const AOM_FRAME_IS_DROPPABLE: aom_codec_frame_flags_t = 2;
pub const AOM_FRAME_IS_ERROR_RESILIENT: aom_codec_frame_flags_t = 64;
pub const AOM_FRAME_IS_INTRAONLY: aom_codec_frame_flags_t = 16;
pub const AOM_FRAME_IS_KEY: aom_codec_frame_flags_t = 1;
pub const AOM_FRAME_IS_SWITCH: aom_codec_frame_flags_t = 32;
pub const AOM_IMG_FMT_HIGHBITDEPTH: core::ffi::c_uint = 2048;
pub const AOM_IMG_FMT_PLANAR: core::ffi::c_uint = 256;
pub const AOM_IMG_FMT_UV_FLIP: core::ffi::c_uint = 512;

// The argument types of the encoder controls, which the original declares with
// `AOM_CTRL_USE_TYPE` for its type-checked control calls.
#[cfg(feature = "encode")]
mod control_types {
    use super::{aom_ext_part_funcs_t, aom_rc_funcs_t};

    pub type aom_codec_control_type_AOME_SET_CPUUSED = core::ffi::c_int;
    pub type aom_codec_control_type_AOME_SET_ENABLEAUTOALTREF = core::ffi::c_uint;
    pub type aom_codec_control_type_AOME_SET_SHARPNESS = core::ffi::c_uint;
    pub type aom_codec_control_type_AOME_SET_STATIC_THRESHOLD = core::ffi::c_uint;
    pub type aom_codec_control_type_AOME_SET_ARNR_MAXFRAMES = core::ffi::c_uint;
    pub type aom_codec_control_type_AOME_SET_ARNR_STRENGTH = core::ffi::c_uint;
    pub type aom_codec_control_type_AOME_SET_TUNING = core::ffi::c_int;
    pub type aom_codec_control_type_AOME_SET_CQ_LEVEL = core::ffi::c_uint;
    pub type aom_codec_control_type_AOME_SET_MAX_INTRA_BITRATE_PCT = core::ffi::c_uint;
    pub type aom_codec_control_type_AOME_SET_MAX_INTER_BITRATE_PCT = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_GF_CBR_BOOST_PCT = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_LOSSLESS = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_ROW_MT = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_TILE_COLUMNS = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_TILE_ROWS = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_TPL_MODEL = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_KEYFRAME_FILTERING = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_FRAME_PARALLEL_DECODING = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_ERROR_RESILIENT_MODE = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_S_FRAME_MODE = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_AQ_MODE = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_FRAME_PERIODIC_BOOST = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_NOISE_SENSITIVITY = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_TUNE_CONTENT = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_CDF_UPDATE_MODE = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_COLOR_PRIMARIES = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_TRANSFER_CHARACTERISTICS = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_MATRIX_COEFFICIENTS = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_CHROMA_SAMPLE_POSITION = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_MIN_GF_INTERVAL = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_MAX_GF_INTERVAL = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_COLOR_RANGE = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_TARGET_SEQ_LEVEL_IDX = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_SUPERBLOCK_SIZE = core::ffi::c_uint;
    pub type aom_codec_control_type_AOME_SET_ENABLEAUTOBWDREF = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_CDEF = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_RESTORATION = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_FORCE_VIDEO_MODE = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_OBMC = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_DISABLE_TRELLIS_QUANT = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_QM = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_QM_MIN = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_QM_MAX = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_QM_Y = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_QM_U = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_QM_V = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_NUM_TG = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_MTU = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_RECT_PARTITIONS = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_AB_PARTITIONS = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_1TO4_PARTITIONS = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_MIN_PARTITION_SIZE = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_MAX_PARTITION_SIZE = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_INTRA_EDGE_FILTER = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_ORDER_HINT = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_TX64 = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_FLIP_IDTX = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_RECT_TX = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_DIST_WTD_COMP = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_REF_FRAME_MVS = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_ALLOW_REF_FRAME_MVS = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_DUAL_FILTER = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_CHROMA_DELTAQ = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_MASKED_COMP = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_ONESIDED_COMP = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_INTERINTRA_COMP = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_SMOOTH_INTERINTRA = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_DIFF_WTD_COMP = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_INTERINTER_WEDGE = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_INTERINTRA_WEDGE = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_GLOBAL_MOTION = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_WARPED_MOTION = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_ALLOW_WARPED_MOTION = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_FILTER_INTRA = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_SMOOTH_INTRA = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_PAETH_INTRA = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_CFL_INTRA = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_SUPERRES = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_OVERLAY = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_PALETTE = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_INTRABC = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_ANGLE_DELTA = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_DELTAQ_MODE = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_DELTALF_MODE = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_SINGLE_TILE_DECODING = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_ENABLE_MOTION_VECTOR_UNIT_TEST = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_TIMING_INFO_TYPE = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_FILM_GRAIN_TEST_VECTOR = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_FILM_GRAIN_TABLE = *const core::ffi::c_char;
    pub type aom_codec_control_type_AV1E_SET_DENOISE_NOISE_LEVEL = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_DENOISE_BLOCK_SIZE = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_CHROMA_SUBSAMPLING_X = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_CHROMA_SUBSAMPLING_Y = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_REDUCED_TX_TYPE_SET = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_INTRA_DCT_ONLY = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_INTER_DCT_ONLY = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_INTRA_DEFAULT_TX_ONLY = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_QUANT_B_ADAPT = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_GF_MAX_PYRAMID_HEIGHT = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_MAX_REFERENCE_FRAMES = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_REDUCED_REFERENCE_SET = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_COEFF_COST_UPD_FREQ = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_MODE_COST_UPD_FREQ = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_MV_COST_UPD_FREQ = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_TIER_MASK = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_MIN_CR = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_VMAF_MODEL_PATH = *const core::ffi::c_char;
    pub type aom_codec_control_type_AV1E_ENABLE_EXT_TILE_DEBUG = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_ENABLE_SB_MULTIPASS_UNIT_TEST = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_GF_MIN_PYRAMID_HEIGHT = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_VBR_CORPUS_COMPLEXITY_LAP = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_DNL_DENOISING = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_DIAGONAL_INTRA = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_DV_COST_UPD_FREQ = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_PARTITION_INFO_PATH = *const core::ffi::c_char;
    pub type aom_codec_control_type_AV1E_SET_EXTERNAL_PARTITION = *mut aom_ext_part_funcs_t;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_DIRECTIONAL_INTRA = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_TX_SIZE_SEARCH = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_DELTAQ_STRENGTH = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_LOOPFILTER_CONTROL = core::ffi::c_int;
    pub type aom_codec_control_type_AOME_SET_VALIDATE_HBD_INPUT = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_AUTO_INTRA_TOOLS_OFF = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_RTC_EXTERNAL_RC = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_FP_MT = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_SKIP_POSTPROC_FILTERING = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_ENABLE_SB_QP_SWEEP = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_QUANTIZER_ONE_PASS = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_ENABLE_RATE_GUIDE_DELTAQ = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_RATE_DISTRIBUTION_INFO = *const core::ffi::c_char;
    pub type aom_codec_control_type_AV1E_SET_BITRATE_ONE_PASS_CBR = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_SVC_FRAME_DROP_MODE = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_MAX_CONSEC_FRAME_DROP_CBR = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_AUTO_TILES = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_POSTENCODE_DROP_RTC = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_MAX_CONSEC_FRAME_DROP_MS_CBR = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_LOW_COMPLEXITY_DECODE = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_SCREEN_CONTENT_DETECTION_MODE = core::ffi::c_int;
    pub type aom_codec_control_type_AV1E_SET_ENABLE_ADAPTIVE_SHARPNESS = core::ffi::c_uint;
    pub type aom_codec_control_type_AV1E_SET_EXTERNAL_RATE_CONTROL = *mut aom_rc_funcs_t;
    pub type aom_codec_control_type_AV1E_SET_MODE_REF_DELTA_ENABLED = core::ffi::c_int;
}
#[cfg(feature = "encode")]
pub use control_types::*;
