// The functions of the original export lists and the types of its headers.
// Public pointers, ownership, callbacks, and bounds follow the original headers.
pub use crate::aom::aom_codec::{aom_codec_control, aom_codec_destroy, aom_codec_err_to_string, aom_codec_error, aom_codec_error_detail, aom_codec_get_caps, aom_codec_iface_name, aom_codec_set_option, aom_codec_version, aom_codec_version_extra_str, aom_codec_version_str, aom_obu_type_to_string};
#[cfg(feature = "decode")]
pub use crate::aom::aom_decoder::{aom_codec_dec_init_ver, aom_codec_decode, aom_codec_get_frame, aom_codec_get_stream_info, aom_codec_peek_stream_info, aom_codec_set_frame_buffer_functions};
#[cfg(feature = "encode")]
pub use crate::aom::aom_encoder::{aom_codec_enc_config_default, aom_codec_enc_config_set, aom_codec_enc_init_ver, aom_codec_encode, aom_codec_get_cx_data, aom_codec_get_global_headers, aom_codec_get_preview_frame, aom_codec_set_cx_data_buf};
pub use crate::aom::aom_image::{aom_img_add_metadata, aom_img_alloc, aom_img_alloc_with_border, aom_img_flip, aom_img_free, aom_img_get_metadata, aom_img_metadata_alloc, aom_img_metadata_free, aom_img_num_metadata, aom_img_plane_height, aom_img_plane_width, aom_img_remove_metadata, aom_img_set_rect, aom_img_wrap};
pub use crate::aom::aom_integer::{aom_uleb_decode, aom_uleb_encode, aom_uleb_encode_fixed_size, aom_uleb_size_in_bytes};
pub use crate::aom_dsp::bitreader_buffer::{aom_rb_bytes_read, aom_rb_read_bit, aom_rb_read_literal, aom_rb_read_unsigned_literal, aom_rb_read_uvlc};
#[cfg(feature = "encode")]
pub use crate::av1::av1_cx_iface::aom_codec_av1_cx;
#[cfg(feature = "decode")]
pub use crate::av1::av1_dx_iface::aom_codec_av1_dx;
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
