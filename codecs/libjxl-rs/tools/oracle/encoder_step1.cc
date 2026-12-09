// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.
// Encoder step 1: the upstream test cases of the step's gate in differential
// form. Each `es1-*` request runs one upstream test case's inputs and settings
// through the original archive and prints what the test observes, so that the
// Rust mirror in tests/parity/encoder_step1.rs compares every output exactly
// instead of the test's tolerance or size expectation. The inputs are the
// tests' own, built with the original's own helpers (Rng); this adapter
// supplies no encoder algorithm.
//
// es1-perm KIND LEN: coeff_order_test.cc TestPermutation (encode half):
//   the permutation of KIND (0 identity, 1 few swaps, 2 few slides,
//   3 random) of LEN entries from Rng(0), EncodePermutation's status and
//   bytes after ZeroPadToByte, and the DecodePermutation roundtrip.
// es1-qw-dc: quant_weights_test.cc DC: DequantMatricesSetCustomDC with
//   {1e5, 1e3, 1e1} (the encode, then the decode roundtrip inside it).
// es1-qw-default: quant_weights_test.cc AllDefault: DequantMatricesSetCustom
//   with kNumQuantTables Library<0> encodings, the roundtripped encodings,
//   and DequantMatricesEncode's bytes of the result.
// es1-qw-single TABLE: quant_weights_test.cc TestSingleQuantMatrix(TABLE)
//   for DCT..AFV0 (TABLE in 0..10): DequantMatricesSetCustom and
//   DequantMatricesEncode bytes.
// es1-qw-raw: quant_weights_test.cc RAW: Rng(0) 3x32x32 matrix on DCT32X32,
//   DequantMatricesSetCustom (with ModularFrameEncoder::AddQuantTable),
//   decoded qtable/qtable_den and DequantMatricesEncode bytes.
// es1-qw-uniform: quant_weights_test.cc DCTUniform: uniform quant 4.0 across
//   all tables, DequantMatricesSetCustom, EnsureComputed(~0u),
//   DequantMatricesSetCustomDC, DequantMatricesEncode bytes, and Matrix words.
// es1-gray-ef PATH XSIZE YSIZE DIST_BITS: jxl_test.cc RoundtripGrayscale
//   through jxl::test::EncodeFile (ImageBundle overload of EncodeFrame) on an
//   8-bit grayscale sRGB raw fixture.
// es1-some XSIZE YSIZE CHANNELS SEED DIST_BITS INTENSITY_BITS: public lossy
//   VarDCT encode at e7 on jxl::test::GetSomeTestImage (uint16 big-endian).
// es1-rt TYPE CHANNELS LOSSLESS CONTAINER: roundtrip_test.cc
//   VerifyRoundtripCompression's encoder half at 63x129 for one interleaved
//   frame of JxlDataType TYPE (GetTestImage<T> samples), every status the
//   test compares and the compressed bytes. The decoder half runs through
//   the dpub-run histories of both decoders (tests/parity/decoder_public.rs).
// es1-ejxl EXPERT DISTANCE N (ID VALUE)xN XSIZE YSIZE CHANNELS BITS TYPE
//   ENDIANNESS INTENSITY COLOR PIXELS FRAME: the pristine EncodeImageJXL
//   (lib/extras/enc/jxl.cc) for the PackedPixelFile that the jxl_test.cc and
//   speed_tier_test.cc cases build with TestImage. The basic info starts from
//   PackedPixelFile's JxlEncoderInitBasicInfo and takes the listed fields
//   (TestImage's SetChannels and SetAllBitDepths, or the extras PNG decoder's
//   DecodeImageAPNG and SetColorData for 8-bit RGB without alpha; ClearMetadata
//   leaves no boxes). COLOR is "e CS WP PRIM TF RI" (the color encoding is
//   primary) or "i PATH" (the decoder's iCCP profile is primary). PIXELS is
//   "z" (Frame::ZeroFill) or "f PATH SOURCE_XSIZE": the top-left crop of a raw
//   fixture (TestImage::CropImage keeps each row's prefix). FRAME is the
//   frame header: duration, is_last, have_crop, crop_x0, crop_y0, xsize,
//   ysize, blendmode, source, alpha, clamp, save_as_reference. Prints
//   EncodeImageJXL's result and bytes.
#include <jxl/cms.h>
#include <jxl/color_encoding.h>
#include <jxl/encode.h>
#include <jxl/memory_manager.h>

#include <algorithm>
#include <cstdint>
#include <cstring>
#include <fstream>
#include <iterator>
#include <iomanip>
#include <iostream>
#include <memory>
#include <numeric>
#include <sstream>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include "lib/extras/codec_in_out.h"
#include "lib/extras/enc/jxl.h"
#include "lib/extras/packed_image.h"
#include "lib/jxl/ac_strategy.h"
#include "lib/jxl/alpha.h"
#include "lib/jxl/base/random.h"
#include "lib/jxl/base/span.h"
#include "lib/jxl/base/status.h"
#include "lib/jxl/coeff_order.h"
#include "lib/jxl/coeff_order_fwd.h"
#include "lib/jxl/color_encoding_internal.h"
#include "lib/jxl/dec_bit_reader.h"
#include "lib/jxl/enc_aux_out.h"
#include "lib/jxl/enc_bit_writer.h"
#include "lib/jxl/enc_coeff_order.h"
#include "lib/jxl/enc_external_image.h"
#include "lib/jxl/enc_modular.h"
#include "lib/jxl/enc_params.h"
#include "lib/jxl/enc_quant_weights.h"
#include "lib/jxl/encode_internal.h"
#include "lib/jxl/frame_header.h"
#include "lib/jxl/image_metadata.h"
#include "lib/jxl/quant_weights.h"
#include "lib/jxl/test_image.h"
#include "lib/jxl/test_utils.h"

namespace {
uint32_t Es1Bits(float v) { uint32_t b; std::memcpy(&b, &v, sizeof(b)); return b; }
float Es1Float(std::istringstream& in) {
  uint32_t bits; in >> bits; float v; std::memcpy(&v, &bits, sizeof(v)); return v;
}
void Es1Hex(jxl::Bytes bytes) {
  std::cout << ' ';
  if (bytes.size() == 0) std::cout << '-';
  for (size_t i = 0; i < bytes.size(); ++i) {
    std::cout << std::hex << std::setw(2) << std::setfill('0') << unsigned(bytes[i]);
  }
  std::cout << std::dec << std::setfill(' ');
}

// coeff_order_test.cc TestPermutation up to RoundtripPermutation, with the
// test's Rng(0) and kSwaps.
void Es1Permutation(JxlMemoryManager* mm, int kind, size_t len) {
  constexpr size_t kSwaps = 32;
  std::vector<jxl::coeff_order_t> perm(len);
  std::iota(perm.begin(), perm.end(), 0);
  jxl::Rng rng(0);
  if (kind == 1) {
    for (size_t i = 0; i < kSwaps; i++) {
      size_t a = rng.UniformU(0, len - 1);
      size_t b = rng.UniformU(0, len - 1);
      std::swap(perm[a], perm[b]);
    }
  }
  if (kind == 2) {
    for (size_t i = 0; i < kSwaps; i++) {
      size_t a = rng.UniformU(0, len - 1);
      size_t b = rng.UniformU(0, len - 1);
      size_t from = std::min(a, b);
      size_t to = std::max(a, b);
      size_t start = perm[from];
      for (size_t j = from; j < to; j++) {
        perm[j] = perm[j + 1];
      }
      perm[to] = start;
    }
  }
  if (kind == 3) {
    rng.Shuffle(perm.data(), perm.size());
  }
  std::cout << "P " << len;
  for (jxl::coeff_order_t v : perm) std::cout << ' ' << v;
  // RoundtripPermutation.
  jxl::BitWriter writer{mm};
  jxl::Status status =
      jxl::EncodePermutation(perm.data(), 0, len, &writer, jxl::LayerType::Header, nullptr);
  std::cout << " W " << int(status.code());
  if (!status) return;
  writer.ZeroPadToByte();
  jxl::Bytes bytes = writer.GetSpan();
  Es1Hex(bytes);
  std::cout << ' ' << bytes.size();
  std::vector<jxl::coeff_order_t> out(len);
  jxl::Status read = true;
  jxl::Status close = true;
  {
    jxl::BitReader reader(bytes);
    read = jxl::DecodePermutation(mm, 0, len, out.data(), &reader);
    close = reader.Close();
  }
  std::cout << " R " << int(read.code()) << ' ' << int(close.code());
  for (jxl::coeff_order_t v : out) std::cout << ' ' << v;
}

void Es1PrintEncoding(const jxl::QuantEncoding& e) {
  std::cout << ' ' << int(e.mode) << ',' << int(e.predefined) << ','
            << e.dct_params.num_distance_bands;
}
}  // namespace

// ---------------------------------------------------------------------------
// roundtrip_test.cc and the EncodeImageJXL cases of jxl_test.cc and
// speed_tier_test.cc.

namespace jxl {
namespace test {
// The extracted original in decode_test_inputs.cc (original_check_impl.inc).
void CheckImpl(bool ok, const char* condition, const char* file, int line);
}  // namespace test
}  // namespace jxl

namespace es1_rt {
// The test's EXPECT_EQ inside the extracted EncodeWithEncoder: recorded and
// printed instead of reported to a test framework.
bool expectations_held = true;
#define EXPECT_EQ(a, b) (es1_rt::expectations_held &= ((a) == (b)))
#define Check(OK) ::jxl::test::CheckImpl((OK), #OK, __FILE__, __LINE__)
// test_utils.cc JxlBasicInfoSetFromPixelFormat.
#include "original_basic_info_from_pixel_format.inc"
// roundtrip_test.cc ConvertTestPixel, GetTestImage and EncodeWithEncoder.
#include "original_roundtrip_test_helpers.inc"
#undef Check
#undef EXPECT_EQ

// VerifyRoundtripCompression's encoder half for the admitted instances: one
// interleaved color frame without extra channels, no resampling, no
// container, lossy. Prints every status the test compares, the queue check
// and the compressed bytes.
template <typename T>
void EncodeHalf(size_t xsize, size_t ysize, const JxlPixelFormat& input_pixel_format,
                bool lossless, bool use_container) {
  const std::vector<uint8_t> original_bytes =
      GetTestImage<T>(xsize, ysize, input_pixel_format);
  JxlEncoder* enc = JxlEncoderCreate(nullptr);
  std::cout << "R " << (enc != nullptr);
  std::cout << ' ' << JxlEncoderSetCodestreamLevel(enc, 10);
  std::cout << ' ' << JxlEncoderUseContainer(enc, use_container);
  JxlBasicInfo basic_info;
  JxlBasicInfoSetFromPixelFormat(&basic_info, &input_pixel_format);
  basic_info.xsize = xsize;
  basic_info.ysize = ysize;
  basic_info.uses_original_profile = lossless;
  uint32_t num_channels = input_pixel_format.num_channels;
  size_t has_interleaved_alpha = num_channels == 2 || num_channels == 4;
  basic_info.num_extra_channels = 0 + has_interleaved_alpha;
  std::cout << ' ' << JxlEncoderSetBasicInfo(enc, &basic_info);
  std::cout << ' ' << enc->metadata.m.num_extra_channels;
  JxlColorEncoding color_encoding;
  if (input_pixel_format.data_type == JXL_TYPE_FLOAT) {
    JxlColorEncodingSetToLinearSRGB(&color_encoding,
                                    /*is_gray=*/input_pixel_format.num_channels < 3);
  } else {
    JxlColorEncodingSetToSRGB(&color_encoding,
                              /*is_gray=*/input_pixel_format.num_channels < 3);
  }
  std::cout << ' ' << JxlEncoderSetColorEncoding(enc, &color_encoding);
  std::cout << ' ' << JxlEncoderSetUpsamplingMode(enc, 1, -1);
  JxlEncoderFrameSettings* frame_settings = JxlEncoderFrameSettingsCreate(enc, nullptr);
  std::cout << ' ' << (frame_settings != nullptr);
  std::cout << ' ' << JxlEncoderSetFrameLossless(frame_settings, lossless);
  std::cout << ' '
            << JxlEncoderAddImageFrame(frame_settings, &input_pixel_format,
                                       static_cast<const void*>(original_bytes.data()),
                                       original_bytes.size());
  std::cout << ' ' << frame_settings->enc->input_queue.empty();
  JxlEncoderCloseInput(enc);
  std::vector<uint8_t> compressed;
  expectations_held = true;
  EncodeWithEncoder(enc, &compressed);
  JxlEncoderDestroy(enc);
  std::cout << ' ' << expectations_held;
  Es1Hex(jxl::Bytes(compressed.data(), compressed.size()));
}

std::string UnhexString(const std::string& hex) {
  if (hex == "-") return {};
  if (hex.size() % 2 != 0) throw std::runtime_error("odd hex length");
  std::string out;
  out.reserve(hex.size() / 2);
  for (size_t i = 0; i < hex.size(); i += 2) {
    out.push_back(static_cast<char>(std::stoul(hex.substr(i, 2), nullptr, 16)));
  }
  return out;
}

// VerifyRoundtripCompression's encoder half with arbitrary extra channels and
// names (FloatFrameRoundtripTest, Uint16FrameRoundtripTest,
// Uint8FrameRoundtripTest of roundtrip_test.cc).
template <typename T>
void EncodeHalfExtraChannels(
    size_t xsize, size_t ysize, const JxlPixelFormat& input_pixel_format,
    bool lossless, bool use_container,
    const std::vector<std::pair<JxlExtraChannelType, std::string>>& extra_channels) {
  JxlPixelFormat extra_channel_pixel_format = input_pixel_format;
  extra_channel_pixel_format.num_channels = 1;
  const std::vector<uint8_t> extra_channel_bytes =
      GetTestImage<T>(xsize, ysize, extra_channel_pixel_format);
  const std::vector<uint8_t> original_bytes =
      GetTestImage<T>(xsize, ysize, input_pixel_format);
  JxlEncoder* enc = JxlEncoderCreate(nullptr);
  bool ok = enc != nullptr;
  ok &= JxlEncoderSetCodestreamLevel(enc, 10) == JXL_ENC_SUCCESS;
  ok &= JxlEncoderUseContainer(enc, use_container) == JXL_ENC_SUCCESS;
  JxlBasicInfo basic_info;
  JxlBasicInfoSetFromPixelFormat(&basic_info, &input_pixel_format);
  basic_info.xsize = xsize;
  basic_info.ysize = ysize;
  basic_info.uses_original_profile = lossless;
  uint32_t num_channels = input_pixel_format.num_channels;
  size_t has_interleaved_alpha = num_channels == 2 || num_channels == 4;
  basic_info.num_extra_channels = extra_channels.size() + has_interleaved_alpha;
  ok &= JxlEncoderSetBasicInfo(enc, &basic_info) == JXL_ENC_SUCCESS;
  const uint32_t actual_num_ec = enc->metadata.m.num_extra_channels;
  JxlColorEncoding color_encoding;
  if (input_pixel_format.data_type == JXL_TYPE_FLOAT) {
    JxlColorEncodingSetToLinearSRGB(&color_encoding,
                                    /*is_gray=*/input_pixel_format.num_channels < 3);
  } else {
    JxlColorEncodingSetToSRGB(&color_encoding,
                              /*is_gray=*/input_pixel_format.num_channels < 3);
  }
  for (size_t index = 0; index < extra_channels.size(); ++index) {
    JxlExtraChannelInfo channel_info;
    JxlEncoderInitExtraChannelInfo(extra_channels[index].first, &channel_info);
    channel_info.bits_per_sample = (lossless ? basic_info.bits_per_sample : 8);
    channel_info.exponent_bits_per_sample =
        (lossless ? basic_info.exponent_bits_per_sample : 0);
    ok &= JxlEncoderSetExtraChannelInfo(enc, index + has_interleaved_alpha,
                                        &channel_info) == JXL_ENC_SUCCESS;
    const std::string& name = extra_channels[index].second;
    ok &= JxlEncoderSetExtraChannelName(enc, index + has_interleaved_alpha,
                                        name.c_str(), name.length()) == JXL_ENC_SUCCESS;
  }
  ok &= JxlEncoderSetColorEncoding(enc, &color_encoding) == JXL_ENC_SUCCESS;
  ok &= JxlEncoderSetUpsamplingMode(enc, 1, -1) == JXL_ENC_SUCCESS;
  JxlEncoderFrameSettings* frame_settings = JxlEncoderFrameSettingsCreate(enc, nullptr);
  ok &= frame_settings != nullptr;
  ok &= JxlEncoderSetFrameLossless(frame_settings, lossless) == JXL_ENC_SUCCESS;
  ok &= JxlEncoderAddImageFrame(frame_settings, &input_pixel_format,
                                static_cast<const void*>(original_bytes.data()),
                                original_bytes.size()) == JXL_ENC_SUCCESS;
  ok &= !frame_settings->enc->input_queue.empty();
  for (size_t index = 0; index < extra_channels.size(); ++index) {
    ok &= JxlEncoderSetExtraChannelBuffer(
              frame_settings, &extra_channel_pixel_format,
              static_cast<const void*>(extra_channel_bytes.data()),
              extra_channel_bytes.size(),
              index + has_interleaved_alpha) == JXL_ENC_SUCCESS;
  }
  JxlEncoderCloseInput(enc);
  std::vector<uint8_t> compressed;
  expectations_held = true;
  EncodeWithEncoder(enc, &compressed);
  JxlEncoderDestroy(enc);
  std::cout << "RE " << (ok && expectations_held) << ' ' << actual_num_ec;
  Es1Hex(jxl::Bytes(compressed.data(), compressed.size()));
}

}  // namespace es1_rt
namespace es1_rt {
std::vector<uint8_t> ReadFile(const std::string& path) {
  std::ifstream file(path, std::ios::binary);
  if (!file) throw std::runtime_error("es1 fixture: " + path);
  return std::vector<uint8_t>(std::istreambuf_iterator<char>(file), {});
}

// The PackedPixelFile that TestImage leaves for the EncodeImageJXL cases
// (see the request description at the top) and EncodeImageJXL itself.
void EncodeImageJxlCase(std::istringstream& in) {
  jxl::extras::JXLCompressParams cparams;
  unsigned expert; size_t nopt; in >> expert;
  cparams.distance = Es1Float(in);
  cparams.allow_expert_options = expert != 0;
  in >> nopt;
  for (size_t i = 0; i < nopt; ++i) {
    unsigned id; int64_t value; in >> id >> value;
    cparams.AddOption(static_cast<JxlEncoderFrameSettingId>(id), value);
  }
  jxl::extras::PackedPixelFile ppf;  // JxlEncoderInitBasicInfo.
  size_t xsize, ysize; unsigned channels, bits, type, endianness;
  in >> xsize >> ysize >> channels >> bits >> type >> endianness;
  ppf.info.xsize = xsize;
  ppf.info.ysize = ysize;
  ppf.info.num_color_channels = channels;
  ppf.info.num_extra_channels = 0;
  ppf.info.bits_per_sample = bits;
  ppf.info.exponent_bits_per_sample = 0;
  ppf.info.alpha_bits = 0;
  ppf.info.alpha_exponent_bits = 0;
  ppf.info.orientation = JXL_ORIENT_IDENTITY;
  ppf.info.intensity_target = Es1Float(in);
  std::string color; in >> color;
  if (color == "e") {
    unsigned cs, wp, prim, tf, ri; in >> cs >> wp >> prim >> tf >> ri;
    ppf.color_encoding.color_space = JxlColorSpace(cs);
    ppf.color_encoding.white_point = JxlWhitePoint(wp);
    ppf.color_encoding.primaries = JxlPrimaries(prim);
    ppf.color_encoding.transfer_function = JxlTransferFunction(tf);
    ppf.color_encoding.rendering_intent = JxlRenderingIntent(ri);
  } else {
    std::string path; in >> path;
    ppf.icc = ReadFile(path);
    ppf.primary_color_representation = jxl::extras::PackedPixelFile::kIccIsPrimary;
  }
  const JxlPixelFormat format = {channels, JxlDataType(type), JxlEndianness(endianness), 0};
  auto frame_or = jxl::extras::PackedFrame::Create(xsize, ysize, format);
  if (!frame_or.ok()) throw std::runtime_error("es1 frame");
  jxl::extras::PackedFrame frame = std::move(frame_or).value_();
  std::string pixels; in >> pixels;
  uint8_t* dst = static_cast<uint8_t*>(frame.color.pixels());
  if (pixels == "z") {
    std::memset(dst, 0, frame.color.pixels_size);
  } else {
    std::string path; size_t source_xsize; in >> path >> source_xsize;
    const std::vector<uint8_t> source = ReadFile(path);
    const size_t row = xsize * channels;
    for (size_t y = 0; y < ysize; ++y) {
      std::memcpy(dst + y * frame.color.stride, source.data() + y * source_xsize * channels, row);
    }
  }
  JxlFrameHeader& h = frame.frame_info;
  int64_t f[12];
  for (int64_t& v : f) in >> v;
  h.duration = f[0];
  h.is_last = f[1];
  h.layer_info.have_crop = f[2];
  h.layer_info.crop_x0 = f[3];
  h.layer_info.crop_y0 = f[4];
  h.layer_info.xsize = f[5];
  h.layer_info.ysize = f[6];
  h.layer_info.blend_info.blendmode = JxlBlendMode(f[7]);
  h.layer_info.blend_info.source = f[8];
  h.layer_info.blend_info.alpha = f[9];
  h.layer_info.blend_info.clamp = f[10];
  h.layer_info.save_as_reference = f[11];
  ppf.frames.emplace_back(std::move(frame));
  std::vector<uint8_t> compressed;
  const bool ok = jxl::extras::EncodeImageJXL(cparams, ppf, /*jpeg_bytes=*/nullptr, &compressed);
  std::cout << "J " << ok;
  Es1Hex(jxl::Bytes(compressed.data(), compressed.size()));
}

void EncodeImageJxlAlphaCase(std::istringstream& in) {
  jxl::extras::JXLCompressParams cparams;
  unsigned expert; size_t nopt; in >> expert;
  cparams.distance = Es1Float(in);
  cparams.alpha_distance = Es1Float(in);
  cparams.allow_expert_options = expert != 0;
  in >> nopt;
  for (size_t i = 0; i < nopt; ++i) {
    unsigned id; int64_t value; in >> id >> value;
    cparams.AddOption(static_cast<JxlEncoderFrameSettingId>(id), value);
  }
  jxl::extras::PackedPixelFile ppf;
  size_t xsize, ysize; unsigned channels, bits, type, endianness;
  in >> xsize >> ysize >> channels >> bits >> type >> endianness;
  const bool has_alpha = channels == 2 || channels == 4;
  ppf.info.xsize = xsize;
  ppf.info.ysize = ysize;
  ppf.info.num_color_channels = has_alpha ? (channels - 1) : channels;
  ppf.info.num_extra_channels = has_alpha ? 1 : 0;
  ppf.info.bits_per_sample = bits;
  ppf.info.exponent_bits_per_sample = 0;
  ppf.info.alpha_bits = has_alpha ? bits : 0;
  ppf.info.alpha_exponent_bits = 0;
  ppf.info.orientation = JXL_ORIENT_IDENTITY;
  ppf.info.intensity_target = Es1Float(in);
  std::string color; in >> color;
  if (color == "e") {
    unsigned cs, wp, prim, tf, ri; in >> cs >> wp >> prim >> tf >> ri;
    ppf.color_encoding.color_space = JxlColorSpace(cs);
    ppf.color_encoding.white_point = JxlWhitePoint(wp);
    ppf.color_encoding.primaries = JxlPrimaries(prim);
    ppf.color_encoding.transfer_function = JxlTransferFunction(tf);
    ppf.color_encoding.rendering_intent = JxlRenderingIntent(ri);
  } else {
    std::string path; in >> path;
    ppf.icc = ReadFile(path);
    ppf.primary_color_representation = jxl::extras::PackedPixelFile::kIccIsPrimary;
  }
  const JxlPixelFormat format = {channels, JxlDataType(type), JxlEndianness(endianness), 0};
  auto frame_or = jxl::extras::PackedFrame::Create(xsize, ysize, format);
  if (!frame_or.ok()) throw std::runtime_error("es1-ejxl-alpha frame");
  jxl::extras::PackedFrame frame = std::move(frame_or).value_();
  std::string pixels; in >> pixels;
  uint8_t* dst = static_cast<uint8_t*>(frame.color.pixels());
  if (pixels == "z") {
    std::memset(dst, 0, frame.color.pixels_size);
  } else if (pixels == "r16") {
    // jxl_test.cc RoundtripAlpha16 synthetic 16-bit RGBA pattern (little-endian).
    for (size_t y = 0; y < ysize; ++y) {
      uint8_t* row = dst + y * frame.color.stride;
      for (size_t x = 0; x < xsize; ++x) {
        uint16_t r = static_cast<uint16_t>(y * 65535 / ysize);
        uint16_t g = static_cast<uint16_t>(x * 65535 / xsize);
        uint16_t b = static_cast<uint16_t>((y + x) * 65535 / (xsize + ysize));
        uint16_t vals[4] = {r, g, b, g};
        for (size_t c = 0; c < 4; ++c) {
          row[(x * 4 + c) * 2] = static_cast<uint8_t>(vals[c] & 0xFF);
          row[(x * 4 + c) * 2 + 1] = static_cast<uint8_t>(vals[c] >> 8);
        }
      }
    }
  } else {
    std::string path; size_t source_xsize; in >> path >> source_xsize;
    const std::vector<uint8_t> source = ReadFile(path);
    const size_t row = xsize * channels;
    for (size_t y = 0; y < ysize; ++y) {
      std::memcpy(dst + y * frame.color.stride, source.data() + y * source_xsize * channels, row);
    }
  }
  JxlFrameHeader& h = frame.frame_info;
  int64_t f[12];
  for (int64_t& v : f) in >> v;
  h.duration = f[0];
  h.is_last = f[1];
  h.layer_info.have_crop = f[2];
  h.layer_info.crop_x0 = f[3];
  h.layer_info.crop_y0 = f[4];
  h.layer_info.xsize = f[5];
  h.layer_info.ysize = f[6];
  h.layer_info.blend_info.blendmode = JxlBlendMode(f[7]);
  h.layer_info.blend_info.source = f[8];
  h.layer_info.blend_info.alpha = f[9];
  h.layer_info.blend_info.clamp = f[10];
  h.layer_info.save_as_reference = f[11];
  ppf.frames.emplace_back(std::move(frame));
  std::vector<uint8_t> compressed;
  const bool ok = jxl::extras::EncodeImageJXL(cparams, ppf, /*jpeg_bytes=*/nullptr, &compressed);
  std::cout << "JA " << ok;
  Es1Hex(jxl::Bytes(compressed.data(), compressed.size()));
}
}  // namespace es1_rt

bool EncoderStep1Command(const std::string& command, std::istringstream& in,
                         JxlMemoryManager* mm) {
  // es1-ckpt is encoder_step1_checkpoints.cc's.
  if (command.rfind("es1-", 0) != 0 || command == "es1-ckpt") return false;
  if (command == "es1-perm") {
    int kind; size_t len; in >> kind >> len;
    Es1Permutation(mm, kind, len);
    return true;
  }
  if (command == "es1-qw-dc") {
    // quant_weights_test.cc DC.
    jxl::DequantMatrices mat;
    float dc_quant[3] = {1e+5, 1e+3, 1e+1};
    const jxl::Status status = jxl::DequantMatricesSetCustomDC(mm, &mat, dc_quant);
    std::cout << "D " << int(status.code());
    for (size_t c = 0; c < 3; c++) {
      std::cout << ' ' << Es1Bits(mat.InvDCQuant(c)) << ' ' << Es1Bits(mat.DCQuant(c));
    }
    return true;
  }
  if (command == "es1-qw-default") {
    // quant_weights_test.cc AllDefault: RoundtripMatrices' encode half.
    std::vector<jxl::QuantEncoding> encodings(jxl::kNumQuantTables,
                                              jxl::QuantEncoding::Library<0>());
    auto mat = jxl::make_unique<jxl::DequantMatrices>();
    auto metadata = jxl::make_unique<jxl::CodecMetadata>();
    jxl::FrameHeader frame_header(metadata.get());
    auto encoder_or = jxl::ModularFrameEncoder::Create(mm, frame_header, jxl::CompressParams{},
                                                       false);
    if (!encoder_or.ok()) throw std::runtime_error("ModularFrameEncoder");
    auto encoder = std::move(encoder_or).value_();
    const jxl::Status status = jxl::DequantMatricesSetCustom(mat.get(), encodings, encoder.get());
    std::cout << "S " << int(status.code()) << ' ' << mat->encodings().size();
    for (const jxl::QuantEncoding& e : mat->encodings()) Es1PrintEncoding(e);
    jxl::BitWriter writer{mm};
    const jxl::Status encoded =
        jxl::DequantMatricesEncode(mm, *mat, &writer, jxl::LayerType::Header, nullptr, nullptr);
    writer.ZeroPadToByte();
    std::cout << " W " << int(encoded.code());
    Es1Hex(writer.GetSpan());
    return true;
  }
  if (command == "es1-qw-single") {
    // quant_weights_test.cc TestSingleQuantMatrix(kind) for DCT..AFV0.
    size_t table_idx;
    in >> table_idx;
    std::vector<jxl::QuantEncoding> encodings(jxl::kNumQuantTables,
                                              jxl::QuantEncoding::Library<0>());
    encodings[table_idx] = jxl::DequantMatrices::Library()[table_idx];
    auto mat = jxl::make_unique<jxl::DequantMatrices>();
    auto metadata = jxl::make_unique<jxl::CodecMetadata>();
    jxl::FrameHeader frame_header(metadata.get());
    auto encoder_or = jxl::ModularFrameEncoder::Create(mm, frame_header, jxl::CompressParams{},
                                                       false);
    if (!encoder_or.ok()) throw std::runtime_error("ModularFrameEncoder");
    auto encoder = std::move(encoder_or).value_();
    const jxl::Status status = jxl::DequantMatricesSetCustom(mat.get(), encodings, encoder.get());
    std::cout << "S " << int(status.code()) << ' ' << mat->encodings().size();
    for (const jxl::QuantEncoding& e : mat->encodings()) Es1PrintEncoding(e);
    jxl::BitWriter writer{mm};
    const jxl::Status encoded =
        jxl::DequantMatricesEncode(mm, *mat, &writer, jxl::LayerType::Header, nullptr, nullptr);
    writer.ZeroPadToByte();
    std::cout << " W " << int(encoded.code());
    Es1Hex(writer.GetSpan());
    return true;
  }
  if (command == "es1-qw-raw") {
    // quant_weights_test.cc RAW: 3x32x32 matrix on DCT32X32 via Rng(0).
    std::vector<jxl::QuantEncoding> encodings(jxl::kNumQuantTables,
                                              jxl::QuantEncoding::Library<0>());
    std::vector<int> matrix(3 * 32 * 32);
    jxl::Rng rng(0);
    for (int& v : matrix) v = rng.UniformI(1, 256);
    jxl::QuantTable quant_table =
        jxl::kAcStrategyToQuantTableMap[static_cast<size_t>(jxl::AcStrategyType::DCT32X32)];
    size_t qt_idx = static_cast<size_t>(quant_table);
    encodings[qt_idx] = jxl::QuantEncoding::RAW(std::move(matrix), 2);
    auto mat = jxl::make_unique<jxl::DequantMatrices>();
    auto metadata = jxl::make_unique<jxl::CodecMetadata>();
    jxl::FrameHeader frame_header(metadata.get());
    auto encoder_or = jxl::ModularFrameEncoder::Create(mm, frame_header, jxl::CompressParams{},
                                                       false);
    if (!encoder_or.ok()) throw std::runtime_error("ModularFrameEncoder");
    auto encoder = std::move(encoder_or).value_();
    const jxl::Status status = jxl::DequantMatricesSetCustom(mat.get(), encodings, encoder.get());
    std::cout << "S " << int(status.code()) << ' ' << mat->encodings().size();
    for (const jxl::QuantEncoding& e : mat->encodings()) Es1PrintEncoding(e);
    const jxl::QuantEncoding& decoded = mat->encodings()[qt_idx];
    std::cout << " Q " << (decoded.qraw.qtable ? decoded.qraw.qtable->size() : 0)
              << ' ' << Es1Bits(decoded.qraw.qtable_den);
    jxl::BitWriter writer{mm};
    const jxl::Status encoded =
        jxl::DequantMatricesEncode(mm, *mat, &writer, jxl::LayerType::Header, nullptr, nullptr);
    writer.ZeroPadToByte();
    std::cout << " W " << int(encoded.code());
    Es1Hex(writer.GetSpan());
    return true;
  }
  if (command == "es1-qw-uniform") {
    // quant_weights_test.cc DCTUniform: uniform quant 4.0 across all tables.
    constexpr float kUniformQuant = 4.0f;
    float weights[3][2] = {{1.0f / kUniformQuant, 0},
                           {1.0f / kUniformQuant, 0},
                           {1.0f / kUniformQuant, 0}};
    jxl::DctQuantWeightParams dct_params(weights);
    std::vector<jxl::QuantEncoding> encodings(jxl::kNumQuantTables,
                                              jxl::QuantEncoding::DCT(dct_params));
    auto mat = jxl::make_unique<jxl::DequantMatrices>();
    auto metadata = jxl::make_unique<jxl::CodecMetadata>();
    jxl::FrameHeader frame_header(metadata.get());
    auto encoder_or = jxl::ModularFrameEncoder::Create(mm, frame_header, jxl::CompressParams{},
                                                       false);
    if (!encoder_or.ok()) throw std::runtime_error("ModularFrameEncoder");
    auto encoder = std::move(encoder_or).value_();
    const jxl::Status st_custom =
        jxl::DequantMatricesSetCustom(mat.get(), encodings, encoder.get());
    const jxl::Status st_comp = mat->EnsureComputed(mm, ~0u);
    const float dc_quant[3] = {1.0f / kUniformQuant, 1.0f / kUniformQuant, 1.0f / kUniformQuant};
    const jxl::Status st_dc = jxl::DequantMatricesSetCustomDC(mm, mat.get(), dc_quant);
    jxl::BitWriter writer{mm};
    const jxl::Status st_enc =
        jxl::DequantMatricesEncode(mm, *mat, &writer, jxl::LayerType::Header, nullptr, nullptr);
    writer.ZeroPadToByte();
    std::cout << "U " << int(st_custom.code()) << ' ' << int(st_comp.code()) << ' '
              << int(st_dc.code()) << ' ' << int(st_enc.code());
    for (size_t c = 0; c < 3; c++) {
      std::cout << ' ' << Es1Bits(mat->InvDCQuant(c)) << ' ' << Es1Bits(mat->DCQuant(c));
    }
    for (size_t i = 0; i < jxl::AcStrategy::kNumValidStrategies; i++) {
      auto kind = static_cast<jxl::AcStrategyType>(i);
      std::cout << ' ' << Es1Bits(mat->Matrix(kind, 0)[0]);
    }
    for (size_t i = 0; i < 64; i++) {
      std::cout << ' ' << Es1Bits(mat->Matrix(jxl::AcStrategyType::DCT, 0)[i]);
    }
    for (size_t i = 0; i < 256; i++) {
      std::cout << ' ' << Es1Bits(mat->Matrix(jxl::AcStrategyType::DCT16X16, 0)[i]);
    }
    Es1Hex(writer.GetSpan());
    return true;
  }
  if (command == "es1-gray-ef") {
    // jxl_test.cc RoundtripGrayscale through test::EncodeFile (ImageBundle).
    std::string path;
    size_t xsize, ysize;
    in >> path >> xsize >> ysize;
    const float distance = Es1Float(in);
    const std::vector<uint8_t> raw = es1_rt::ReadFile(path);
    auto io = jxl::make_unique<jxl::CodecInOut>(mm);
    if (!io->SetSize(xsize, ysize)) throw std::runtime_error("es1-gray-ef SetSize");
    io->metadata.m.SetUintSamples(8);
    io->metadata.m.color_encoding = jxl::ColorEncoding::SRGB(/*is_gray=*/true);
    io->metadata.m.xyb_encoded = true;
    const JxlPixelFormat format = {1, JXL_TYPE_UINT8, JXL_BIG_ENDIAN, 0};
    if (!jxl::ConvertFromExternal(jxl::Bytes(raw.data(), raw.size()), xsize, ysize,
                                  io->metadata.m.color_encoding, 8, format, nullptr, &io->Main(),
                                  /*set_alpha=*/false)) {
      throw std::runtime_error("es1-gray-ef ConvertFromExternal");
    }
    jxl::CompressParams cparams;
    cparams.butteraugli_distance = distance;
    std::vector<uint8_t> compressed;
    const jxl::Status st = jxl::test::EncodeFile(cparams, io.get(), &compressed);
    std::cout << "G " << int(st.code());
    Es1Hex(jxl::Bytes(compressed.data(), compressed.size()));
    return true;
  }
  if (command == "es1-some") {
    // Public lossy VarDCT e7 encode of GetSomeTestImage (uint16 big-endian).
    size_t xsize, ysize;
    uint32_t channels;
    uint16_t seed;
    in >> xsize >> ysize >> channels >> seed;
    const float distance = Es1Float(in);
    const float intensity = Es1Float(in);
    const std::vector<uint8_t> pixels =
        jxl::test::GetSomeTestImage(xsize, ysize, channels, seed);
    JxlEncoder* enc = JxlEncoderCreate(nullptr);
    JxlBasicInfo info;
    JxlEncoderInitBasicInfo(&info);
    info.xsize = xsize;
    info.ysize = ysize;
    info.bits_per_sample = 16;
    info.exponent_bits_per_sample = 0;
    info.num_color_channels = channels;
    info.num_extra_channels = 0;
    info.alpha_bits = 0;
    info.alpha_exponent_bits = 0;
    info.intensity_target = intensity;
    JxlColorEncoding color;
    JxlColorEncodingSetToSRGB(&color, /*is_gray=*/channels == 1);
    bool ok = enc != nullptr;
    ok &= JxlEncoderSetBasicInfo(enc, &info) == JXL_ENC_SUCCESS;
    ok &= JxlEncoderSetColorEncoding(enc, &color) == JXL_ENC_SUCCESS;
    JxlEncoderFrameSettings* settings = JxlEncoderFrameSettingsCreate(enc, nullptr);
    ok &= settings != nullptr;
    ok &= JxlEncoderSetFrameDistance(settings, distance) == JXL_ENC_SUCCESS;
    const JxlPixelFormat format = {channels, JXL_TYPE_UINT16, JXL_BIG_ENDIAN, 0};
    ok &= JxlEncoderAddImageFrame(settings, &format, pixels.data(), pixels.size()) ==
          JXL_ENC_SUCCESS;
    JxlEncoderCloseInput(enc);
    std::vector<uint8_t> compressed;
    es1_rt::expectations_held = true;
    es1_rt::EncodeWithEncoder(enc, &compressed);
    JxlEncoderDestroy(enc);
    std::cout << "T " << (ok && es1_rt::expectations_held);
    Es1Hex(jxl::Bytes(compressed.data(), compressed.size()));
    return true;
  }
  if (command == "es1-rt") {
    unsigned type, channels, lossless, container;
    in >> type >> channels >> lossless >> container;
    const JxlPixelFormat format = {channels, JxlDataType(type), JXL_NATIVE_ENDIAN, 0};
    if (type == JXL_TYPE_FLOAT) {
      es1_rt::EncodeHalf<float>(63, 129, format, lossless != 0, container != 0);
    } else if (type == JXL_TYPE_UINT16) {
      es1_rt::EncodeHalf<uint16_t>(63, 129, format, lossless != 0, container != 0);
    } else {
      es1_rt::EncodeHalf<uint8_t>(63, 129, format, lossless != 0, container != 0);
    }
    return true;
  }
  if (command == "es1-ejxl") {
    es1_rt::EncodeImageJxlCase(in);
    return true;
  }
  if (command == "es1-ejxl-alpha") {
    es1_rt::EncodeImageJxlAlphaCase(in);
    return true;
  }
  if (command == "es1-rt-ec") {
    unsigned type, channels, lossless, container;
    size_t num_ec;
    in >> type >> channels >> lossless >> container >> num_ec;
    std::vector<std::pair<JxlExtraChannelType, std::string>> ecs;
    ecs.reserve(num_ec);
    for (size_t i = 0; i < num_ec; ++i) {
      unsigned ec_type;
      std::string name_hex;
      in >> ec_type >> name_hex;
      ecs.emplace_back(static_cast<JxlExtraChannelType>(ec_type),
                       es1_rt::UnhexString(name_hex));
    }
    const JxlPixelFormat format = {channels, JxlDataType(type), JXL_NATIVE_ENDIAN, 0};
    if (type == JXL_TYPE_FLOAT) {
      es1_rt::EncodeHalfExtraChannels<float>(63, 129, format, lossless != 0, container != 0, ecs);
    } else if (type == JXL_TYPE_UINT16) {
      es1_rt::EncodeHalfExtraChannels<uint16_t>(63, 129, format, lossless != 0, container != 0,
                                                ecs);
    } else {
      es1_rt::EncodeHalfExtraChannels<uint8_t>(63, 129, format, lossless != 0, container != 0, ecs);
    }
    return true;
  }
  if (command == "es1-alpha-ef") {
    // jxl_test.cc RoundtripAlpha and RoundtripAlphaPremultiplied through
    // test::EncodeFile (ImageBundle overload of EncodeFrame) on an 8-bit RGBA
    // raw fixture.
    std::string path;
    size_t source_xsize, xsize, ysize;
    unsigned premul;
    in >> path >> source_xsize >> xsize >> ysize >> premul;
    const float distance = Es1Float(in);
    const std::vector<uint8_t> source = es1_rt::ReadFile(path);
    std::vector<uint8_t> cropped(xsize * ysize * 4);
    for (size_t y = 0; y < ysize; ++y) {
      std::memcpy(cropped.data() + y * xsize * 4,
                  source.data() + y * source_xsize * 4, xsize * 4);
    }
    auto io = jxl::make_unique<jxl::CodecInOut>(mm);
    if (!io->SetSize(xsize, ysize)) throw std::runtime_error("es1-alpha-ef SetSize");
    io->metadata.m.SetUintSamples(8);
    io->metadata.m.SetAlphaBits(8);
    io->metadata.m.color_encoding = jxl::ColorEncoding::SRGB(/*is_gray=*/false);
    io->metadata.m.xyb_encoded = true;
    const JxlPixelFormat format = {4, JXL_TYPE_UINT8, JXL_BIG_ENDIAN, 0};
    if (!jxl::ConvertFromExternal(jxl::Bytes(cropped.data(), cropped.size()), xsize, ysize,
                                  io->metadata.m.color_encoding, 8, format, nullptr, &io->Main(),
                                  /*set_alpha=*/true)) {
      throw std::runtime_error("es1-alpha-ef ConvertFromExternal");
    }
    if (premul != 0) {
      jxl::Image3F* color = io->Main().color();
      const jxl::ImageF* alpha = io->Main().alpha();
      for (size_t y = 0; y < color->ysize(); ++y) {
        jxl::PremultiplyAlpha(color->PlaneRow(0, y), color->PlaneRow(1, y),
                              color->PlaneRow(2, y), alpha->Row(y), color->xsize());
      }
      jxl::ExtraChannelInfo* eci = io->metadata.m.Find(jxl::ExtraChannel::kAlpha);
      eci->alpha_associated = true;
    }
    jxl::CompressParams cparams;
    cparams.butteraugli_distance = distance;
    cparams.SetCms(*JxlGetDefaultCms());
    std::vector<uint8_t> compressed;
    const jxl::Status st = jxl::test::EncodeFile(cparams, io.get(), &compressed);
    std::cout << "A " << int(st.code());
    Es1Hex(jxl::Bytes(compressed.data(), compressed.size()));
    return true;
  }
  throw std::runtime_error("unknown encoder step 1 command");
}
