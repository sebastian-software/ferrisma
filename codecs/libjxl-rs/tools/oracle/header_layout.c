// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.
// Measures the public header struct layouts, enumerators, and version macros
// of the pinned upstream libjxl C headers with a C11 compiler for `jxl_oracle`
// (`header-layout` command). Replaces `decoder_abi_layout.c` after retiring
// the `ferrisma-libjxl-abi` crate (issue #743).
#include <jxl/decode.h>
#include <jxl/encode.h>
#include <jxl/stats.h>
#include <stdalign.h>
#include <stdarg.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>

static char layout[65536];
static size_t used;

static void Put(const char* format, ...) {
  va_list args;
  va_start(args, format);
  int n = vsnprintf(layout + used, sizeof(layout) - used, format, args);
  va_end(args);
  if (n < 0 || (size_t)n >= sizeof(layout) - used) abort();
  used += (size_t)n;
}

#define STRUCT(T) Put(" S:%s:%zu:%zu", #T, sizeof(T), alignof(T))
#define STRUCT_TAG(T) Put(" S:%s:%zu:%zu", #T, sizeof(struct T), alignof(struct T))
#define FIELD(T, f) Put(" O:%s.%s:%zu", #T, #f, offsetof(T, f))
#define FIELD_TAG(T, f) Put(" O:%s.%s:%zu", #T, #f, offsetof(struct T, f))
#define ENUM(v) Put(" E:%s:%lld", #v, (long long)(v))

const char* HeaderLayout(void) {
  used = 0;
  layout[0] = 0;
  Put("V:%u EV:%u:%d.%d.%d", JxlDecoderVersion(), JxlEncoderVersion(), JPEGXL_MAJOR_VERSION,
      JPEGXL_MINOR_VERSION, JPEGXL_PATCH_VERSION);

  // types.h
  STRUCT(JxlPixelFormat);
  FIELD(JxlPixelFormat, num_channels);
  FIELD(JxlPixelFormat, data_type);
  FIELD(JxlPixelFormat, endianness);
  FIELD(JxlPixelFormat, align);
  STRUCT(JxlBitDepth);
  FIELD(JxlBitDepth, type);
  FIELD(JxlBitDepth, bits_per_sample);
  FIELD(JxlBitDepth, exponent_bits_per_sample);
  STRUCT(JxlBoxType);
  STRUCT(JXL_BOOL);
  STRUCT(JxlDataType);
  STRUCT(JxlEndianness);
  STRUCT(JxlBitDepthType);
  ENUM(JXL_TRUE);
  ENUM(JXL_FALSE);
  ENUM(JXL_TYPE_FLOAT);
  ENUM(JXL_TYPE_UINT8);
  ENUM(JXL_TYPE_UINT16);
  ENUM(JXL_TYPE_FLOAT16);
  ENUM(JXL_NATIVE_ENDIAN);
  ENUM(JXL_LITTLE_ENDIAN);
  ENUM(JXL_BIG_ENDIAN);
  ENUM(JXL_BIT_DEPTH_FROM_PIXEL_FORMAT);
  ENUM(JXL_BIT_DEPTH_FROM_CODESTREAM);
  ENUM(JXL_BIT_DEPTH_CUSTOM);

  // memory_manager.h
  STRUCT(JxlMemoryManager);
  FIELD(JxlMemoryManager, opaque);
  FIELD(JxlMemoryManager, alloc);
  FIELD(JxlMemoryManager, free);

  // codestream_header.h
  STRUCT(JxlOrientation);
  ENUM(JXL_ORIENT_IDENTITY);
  ENUM(JXL_ORIENT_FLIP_HORIZONTAL);
  ENUM(JXL_ORIENT_ROTATE_180);
  ENUM(JXL_ORIENT_FLIP_VERTICAL);
  ENUM(JXL_ORIENT_TRANSPOSE);
  ENUM(JXL_ORIENT_ROTATE_90_CW);
  ENUM(JXL_ORIENT_ANTI_TRANSPOSE);
  ENUM(JXL_ORIENT_ROTATE_90_CCW);
  STRUCT(JxlExtraChannelType);
  ENUM(JXL_CHANNEL_ALPHA);
  ENUM(JXL_CHANNEL_DEPTH);
  ENUM(JXL_CHANNEL_SPOT_COLOR);
  ENUM(JXL_CHANNEL_SELECTION_MASK);
  ENUM(JXL_CHANNEL_BLACK);
  ENUM(JXL_CHANNEL_CFA);
  ENUM(JXL_CHANNEL_THERMAL);
  ENUM(JXL_CHANNEL_RESERVED0);
  ENUM(JXL_CHANNEL_RESERVED1);
  ENUM(JXL_CHANNEL_RESERVED2);
  ENUM(JXL_CHANNEL_RESERVED3);
  ENUM(JXL_CHANNEL_RESERVED4);
  ENUM(JXL_CHANNEL_RESERVED5);
  ENUM(JXL_CHANNEL_RESERVED6);
  ENUM(JXL_CHANNEL_RESERVED7);
  ENUM(JXL_CHANNEL_UNKNOWN);
  ENUM(JXL_CHANNEL_OPTIONAL);
  STRUCT(JxlPreviewHeader);
  FIELD(JxlPreviewHeader, xsize);
  FIELD(JxlPreviewHeader, ysize);
  STRUCT(JxlAnimationHeader);
  FIELD(JxlAnimationHeader, tps_numerator);
  FIELD(JxlAnimationHeader, tps_denominator);
  FIELD(JxlAnimationHeader, num_loops);
  FIELD(JxlAnimationHeader, have_timecodes);
  STRUCT(JxlBasicInfo);
  FIELD(JxlBasicInfo, have_container);
  FIELD(JxlBasicInfo, xsize);
  FIELD(JxlBasicInfo, ysize);
  FIELD(JxlBasicInfo, bits_per_sample);
  FIELD(JxlBasicInfo, exponent_bits_per_sample);
  FIELD(JxlBasicInfo, intensity_target);
  FIELD(JxlBasicInfo, min_nits);
  FIELD(JxlBasicInfo, relative_to_max_display);
  FIELD(JxlBasicInfo, linear_below);
  FIELD(JxlBasicInfo, uses_original_profile);
  FIELD(JxlBasicInfo, have_preview);
  FIELD(JxlBasicInfo, have_animation);
  FIELD(JxlBasicInfo, orientation);
  FIELD(JxlBasicInfo, num_color_channels);
  FIELD(JxlBasicInfo, num_extra_channels);
  FIELD(JxlBasicInfo, alpha_bits);
  FIELD(JxlBasicInfo, alpha_exponent_bits);
  FIELD(JxlBasicInfo, alpha_premultiplied);
  FIELD(JxlBasicInfo, preview);
  FIELD(JxlBasicInfo, animation);
  FIELD(JxlBasicInfo, intrinsic_xsize);
  FIELD(JxlBasicInfo, intrinsic_ysize);
  FIELD(JxlBasicInfo, padding);
  STRUCT(JxlExtraChannelInfo);
  FIELD(JxlExtraChannelInfo, type);
  FIELD(JxlExtraChannelInfo, bits_per_sample);
  FIELD(JxlExtraChannelInfo, exponent_bits_per_sample);
  FIELD(JxlExtraChannelInfo, dim_shift);
  FIELD(JxlExtraChannelInfo, name_length);
  FIELD(JxlExtraChannelInfo, alpha_premultiplied);
  FIELD(JxlExtraChannelInfo, spot_color);
  FIELD(JxlExtraChannelInfo, cfa_channel);
  STRUCT(JxlHeaderExtensions);
  FIELD(JxlHeaderExtensions, extensions);
  STRUCT(JxlBlendMode);
  ENUM(JXL_BLEND_REPLACE);
  ENUM(JXL_BLEND_ADD);
  ENUM(JXL_BLEND_BLEND);
  ENUM(JXL_BLEND_MULADD);
  ENUM(JXL_BLEND_MUL);
  STRUCT(JxlBlendInfo);
  FIELD(JxlBlendInfo, blendmode);
  FIELD(JxlBlendInfo, source);
  FIELD(JxlBlendInfo, alpha);
  FIELD(JxlBlendInfo, clamp);
  STRUCT(JxlLayerInfo);
  FIELD(JxlLayerInfo, have_crop);
  FIELD(JxlLayerInfo, crop_x0);
  FIELD(JxlLayerInfo, crop_y0);
  FIELD(JxlLayerInfo, xsize);
  FIELD(JxlLayerInfo, ysize);
  FIELD(JxlLayerInfo, blend_info);
  FIELD(JxlLayerInfo, save_as_reference);
  STRUCT(JxlFrameHeader);
  FIELD(JxlFrameHeader, duration);
  FIELD(JxlFrameHeader, timecode);
  FIELD(JxlFrameHeader, name_length);
  FIELD(JxlFrameHeader, is_last);
  FIELD(JxlFrameHeader, layer_info);

  // color_encoding.h
  STRUCT(JxlColorSpace);
  ENUM(JXL_COLOR_SPACE_RGB);
  ENUM(JXL_COLOR_SPACE_GRAY);
  ENUM(JXL_COLOR_SPACE_XYB);
  ENUM(JXL_COLOR_SPACE_UNKNOWN);
  STRUCT(JxlWhitePoint);
  ENUM(JXL_WHITE_POINT_D65);
  ENUM(JXL_WHITE_POINT_CUSTOM);
  ENUM(JXL_WHITE_POINT_E);
  ENUM(JXL_WHITE_POINT_DCI);
  STRUCT(JxlPrimaries);
  ENUM(JXL_PRIMARIES_SRGB);
  ENUM(JXL_PRIMARIES_CUSTOM);
  ENUM(JXL_PRIMARIES_2100);
  ENUM(JXL_PRIMARIES_P3);
  STRUCT(JxlTransferFunction);
  ENUM(JXL_TRANSFER_FUNCTION_709);
  ENUM(JXL_TRANSFER_FUNCTION_UNKNOWN);
  ENUM(JXL_TRANSFER_FUNCTION_LINEAR);
  ENUM(JXL_TRANSFER_FUNCTION_SRGB);
  ENUM(JXL_TRANSFER_FUNCTION_PQ);
  ENUM(JXL_TRANSFER_FUNCTION_DCI);
  ENUM(JXL_TRANSFER_FUNCTION_HLG);
  ENUM(JXL_TRANSFER_FUNCTION_GAMMA);
  STRUCT(JxlRenderingIntent);
  ENUM(JXL_RENDERING_INTENT_PERCEPTUAL);
  ENUM(JXL_RENDERING_INTENT_RELATIVE);
  ENUM(JXL_RENDERING_INTENT_SATURATION);
  ENUM(JXL_RENDERING_INTENT_ABSOLUTE);
  STRUCT(JxlColorEncoding);
  FIELD(JxlColorEncoding, color_space);
  FIELD(JxlColorEncoding, white_point);
  FIELD(JxlColorEncoding, white_point_xy);
  FIELD(JxlColorEncoding, primaries);
  FIELD(JxlColorEncoding, primaries_red_xy);
  FIELD(JxlColorEncoding, primaries_green_xy);
  FIELD(JxlColorEncoding, primaries_blue_xy);
  FIELD(JxlColorEncoding, transfer_function);
  FIELD(JxlColorEncoding, gamma);
  FIELD(JxlColorEncoding, rendering_intent);

  // cms_interface.h
  STRUCT(JxlColorProfile);
  FIELD(JxlColorProfile, icc);
  FIELD(JxlColorProfile, icc.data);
  FIELD(JxlColorProfile, icc.size);
  FIELD(JxlColorProfile, color_encoding);
  FIELD(JxlColorProfile, num_channels);
  STRUCT(JxlCmsInterface);
  FIELD(JxlCmsInterface, set_fields_data);
  FIELD(JxlCmsInterface, set_fields_from_icc);
  FIELD(JxlCmsInterface, init_data);
  FIELD(JxlCmsInterface, init);
  FIELD(JxlCmsInterface, get_src_buf);
  FIELD(JxlCmsInterface, get_dst_buf);
  FIELD(JxlCmsInterface, run);
  FIELD(JxlCmsInterface, destroy);

  // decode.h
  STRUCT(JxlSignature);
  ENUM(JXL_SIG_NOT_ENOUGH_BYTES);
  ENUM(JXL_SIG_INVALID);
  ENUM(JXL_SIG_CODESTREAM);
  ENUM(JXL_SIG_CONTAINER);
  STRUCT(JxlDecoderStatus);
  ENUM(JXL_DEC_SUCCESS);
  ENUM(JXL_DEC_ERROR);
  ENUM(JXL_DEC_NEED_MORE_INPUT);
  ENUM(JXL_DEC_NEED_PREVIEW_OUT_BUFFER);
  ENUM(JXL_DEC_NEED_IMAGE_OUT_BUFFER);
  ENUM(JXL_DEC_JPEG_NEED_MORE_OUTPUT);
  ENUM(JXL_DEC_BOX_NEED_MORE_OUTPUT);
  ENUM(JXL_DEC_BASIC_INFO);
  ENUM(JXL_DEC_COLOR_ENCODING);
  ENUM(JXL_DEC_PREVIEW_IMAGE);
  ENUM(JXL_DEC_FRAME);
  ENUM(JXL_DEC_FULL_IMAGE);
  ENUM(JXL_DEC_JPEG_RECONSTRUCTION);
  ENUM(JXL_DEC_BOX);
  ENUM(JXL_DEC_FRAME_PROGRESSION);
  ENUM(JXL_DEC_BOX_COMPLETE);
  STRUCT(JxlProgressiveDetail);
  ENUM(kFrames);
  ENUM(kDC);
  ENUM(kLastPasses);
  ENUM(kPasses);
  ENUM(kDCProgressive);
  ENUM(kDCGroups);
  ENUM(kGroups);
  STRUCT(JxlColorProfileTarget);
  ENUM(JXL_COLOR_PROFILE_TARGET_ORIGINAL);
  ENUM(JXL_COLOR_PROFILE_TARGET_DATA);

  // encode.h
  STRUCT(JxlEncoderStatus);
  ENUM(JXL_ENC_SUCCESS);
  ENUM(JXL_ENC_ERROR);
  ENUM(JXL_ENC_NEED_MORE_OUTPUT);
  STRUCT(JxlEncoderError);
  ENUM(JXL_ENC_ERR_OK);
  ENUM(JXL_ENC_ERR_GENERIC);
  ENUM(JXL_ENC_ERR_OOM);
  ENUM(JXL_ENC_ERR_JBRD);
  ENUM(JXL_ENC_ERR_BAD_INPUT);
  ENUM(JXL_ENC_ERR_NOT_SUPPORTED);
  ENUM(JXL_ENC_ERR_API_USAGE);
  STRUCT(JxlEncoderFrameSettingId);
  ENUM(JXL_ENC_FRAME_SETTING_EFFORT);
  ENUM(JXL_ENC_FRAME_SETTING_DECODING_SPEED);
  ENUM(JXL_ENC_FRAME_SETTING_RESAMPLING);
  ENUM(JXL_ENC_FRAME_SETTING_EXTRA_CHANNEL_RESAMPLING);
  ENUM(JXL_ENC_FRAME_SETTING_ALREADY_DOWNSAMPLED);
  ENUM(JXL_ENC_FRAME_SETTING_PHOTON_NOISE);
  ENUM(JXL_ENC_FRAME_SETTING_NOISE);
  ENUM(JXL_ENC_FRAME_SETTING_DOTS);
  ENUM(JXL_ENC_FRAME_SETTING_PATCHES);
  ENUM(JXL_ENC_FRAME_SETTING_EPF);
  ENUM(JXL_ENC_FRAME_SETTING_GABORISH);
  ENUM(JXL_ENC_FRAME_SETTING_MODULAR);
  ENUM(JXL_ENC_FRAME_SETTING_KEEP_INVISIBLE);
  ENUM(JXL_ENC_FRAME_SETTING_GROUP_ORDER);
  ENUM(JXL_ENC_FRAME_SETTING_GROUP_ORDER_CENTER_X);
  ENUM(JXL_ENC_FRAME_SETTING_GROUP_ORDER_CENTER_Y);
  ENUM(JXL_ENC_FRAME_SETTING_RESPONSIVE);
  ENUM(JXL_ENC_FRAME_SETTING_PROGRESSIVE_AC);
  ENUM(JXL_ENC_FRAME_SETTING_QPROGRESSIVE_AC);
  ENUM(JXL_ENC_FRAME_SETTING_PROGRESSIVE_DC);
  ENUM(JXL_ENC_FRAME_SETTING_CHANNEL_COLORS_GLOBAL_PERCENT);
  ENUM(JXL_ENC_FRAME_SETTING_CHANNEL_COLORS_GROUP_PERCENT);
  ENUM(JXL_ENC_FRAME_SETTING_PALETTE_COLORS);
  ENUM(JXL_ENC_FRAME_SETTING_LOSSY_PALETTE);
  ENUM(JXL_ENC_FRAME_SETTING_COLOR_TRANSFORM);
  ENUM(JXL_ENC_FRAME_SETTING_MODULAR_COLOR_SPACE);
  ENUM(JXL_ENC_FRAME_SETTING_MODULAR_GROUP_SIZE);
  ENUM(JXL_ENC_FRAME_SETTING_MODULAR_PREDICTOR);
  ENUM(JXL_ENC_FRAME_SETTING_MODULAR_MA_TREE_LEARNING_PERCENT);
  ENUM(JXL_ENC_FRAME_SETTING_MODULAR_NB_PREV_CHANNELS);
  ENUM(JXL_ENC_FRAME_SETTING_JPEG_RECON_CFL);
  ENUM(JXL_ENC_FRAME_INDEX_BOX);
  ENUM(JXL_ENC_FRAME_SETTING_BROTLI_EFFORT);
  ENUM(JXL_ENC_FRAME_SETTING_JPEG_COMPRESS_BOXES);
  ENUM(JXL_ENC_FRAME_SETTING_BUFFERING);
  ENUM(JXL_ENC_FRAME_SETTING_JPEG_KEEP_EXIF);
  ENUM(JXL_ENC_FRAME_SETTING_JPEG_KEEP_XMP);
  ENUM(JXL_ENC_FRAME_SETTING_JPEG_KEEP_JUMBF);
  ENUM(JXL_ENC_FRAME_SETTING_USE_FULL_IMAGE_HEURISTICS);
  ENUM(JXL_ENC_FRAME_SETTING_DISABLE_PERCEPTUAL_HEURISTICS);
  ENUM(JXL_ENC_FRAME_SETTING_OUTPUT_MODE);
  ENUM(JXL_ENC_FRAME_SETTING_STRIP_ALPHA);
  ENUM(JXL_ENC_FRAME_SETTING_JPEG_RECON_LFS);
  ENUM(JXL_ENC_FRAME_SETTING_FILL_ENUM);
  STRUCT_TAG(JxlEncoderOutputProcessor);
  FIELD_TAG(JxlEncoderOutputProcessor, opaque);
  FIELD_TAG(JxlEncoderOutputProcessor, get_buffer);
  FIELD_TAG(JxlEncoderOutputProcessor, release_buffer);
  FIELD_TAG(JxlEncoderOutputProcessor, seek);
  FIELD_TAG(JxlEncoderOutputProcessor, set_finalized_position);
  STRUCT_TAG(JxlChunkedFrameInputSource);
  FIELD_TAG(JxlChunkedFrameInputSource, opaque);
  FIELD_TAG(JxlChunkedFrameInputSource, get_color_channels_pixel_format);
  FIELD_TAG(JxlChunkedFrameInputSource, get_color_channel_data_at);
  FIELD_TAG(JxlChunkedFrameInputSource, get_extra_channel_pixel_format);
  FIELD_TAG(JxlChunkedFrameInputSource, get_extra_channel_data_at);
  FIELD_TAG(JxlChunkedFrameInputSource, release_buffer);

  // stats.h
  STRUCT(JxlEncoderStatsKey);
  ENUM(JXL_ENC_STAT_HEADER_BITS);
  ENUM(JXL_ENC_STAT_TOC_BITS);
  ENUM(JXL_ENC_STAT_DICTIONARY_BITS);
  ENUM(JXL_ENC_STAT_SPLINES_BITS);
  ENUM(JXL_ENC_STAT_NOISE_BITS);
  ENUM(JXL_ENC_STAT_QUANT_BITS);
  ENUM(JXL_ENC_STAT_MODULAR_TREE_BITS);
  ENUM(JXL_ENC_STAT_MODULAR_GLOBAL_BITS);
  ENUM(JXL_ENC_STAT_DC_BITS);
  ENUM(JXL_ENC_STAT_MODULAR_DC_GROUP_BITS);
  ENUM(JXL_ENC_STAT_CONTROL_FIELDS_BITS);
  ENUM(JXL_ENC_STAT_COEF_ORDER_BITS);
  ENUM(JXL_ENC_STAT_AC_HISTOGRAM_BITS);
  ENUM(JXL_ENC_STAT_AC_BITS);
  ENUM(JXL_ENC_STAT_MODULAR_AC_GROUP_BITS);
  ENUM(JXL_ENC_STAT_NUM_SMALL_BLOCKS);
  ENUM(JXL_ENC_STAT_NUM_DCT4X8_BLOCKS);
  ENUM(JXL_ENC_STAT_NUM_AFV_BLOCKS);
  ENUM(JXL_ENC_STAT_NUM_DCT8_BLOCKS);
  ENUM(JXL_ENC_STAT_NUM_DCT8X32_BLOCKS);
  ENUM(JXL_ENC_STAT_NUM_DCT16_BLOCKS);
  ENUM(JXL_ENC_STAT_NUM_DCT16X32_BLOCKS);
  ENUM(JXL_ENC_STAT_NUM_DCT32_BLOCKS);
  ENUM(JXL_ENC_STAT_NUM_DCT32X64_BLOCKS);
  ENUM(JXL_ENC_STAT_NUM_DCT64_BLOCKS);
  ENUM(JXL_ENC_STAT_NUM_BUTTERAUGLI_ITERS);
  ENUM(JXL_ENC_NUM_STATS);
  return layout;
}
