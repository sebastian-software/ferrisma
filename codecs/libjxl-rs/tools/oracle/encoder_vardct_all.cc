// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.
// Observation adapter for encoder step 7 (issue #112): Butteraugli diffmap,
// Separable5, enc_linalg, enc_optimize, enc_photon_noise, and internal
// CompressParams modes (max_error_mode, manual_noise, manual_xyb_factors,
// custom_splines). Calls pristine upstream functions only.

#include <jxl/cms.h>
#include <jxl/memory_manager.h>
#include <jxl/types.h>

#include <cmath>
#include <cstdint>
#include <cstring>
#include <iomanip>
#include <iostream>
#include <sstream>
#include <string>
#include <vector>

#include "lib/jxl/base/span.h"
#include "lib/jxl/butteraugli/butteraugli.h"
#include "lib/jxl/color_encoding_internal.h"
#include "lib/jxl/convolve.h"
#include "lib/jxl/enc_frame.h"
#include "lib/jxl/enc_linalg.h"
#include "lib/jxl/enc_optimize.h"
#include "lib/jxl/enc_params.h"
#include "lib/jxl/enc_photon_noise.h"
#include "lib/jxl/encode_internal.h"
#include "lib/jxl/image.h"
#include "lib/jxl/image_metadata.h"
#include "lib/jxl/splines.h"

namespace {

std::string HexU32(uint32_t v) {
  std::ostringstream o;
  o << std::hex << std::setw(8) << std::setfill('0') << v;
  return o.str();
}

std::string HexF32(float f) {
  uint32_t u = 0;
  std::memcpy(&u, &f, sizeof(u));
  return HexU32(u);
}

std::string HexU64(uint64_t v) {
  std::ostringstream o;
  o << std::hex << std::setw(16) << std::setfill('0') << v;
  return o.str();
}

std::string HexF64(double d) {
  uint64_t u = 0;
  std::memcpy(&u, &d, sizeof(u));
  return HexU64(u);
}

float ParseF32Hex(const std::string& s) {
  uint32_t u = static_cast<uint32_t>(std::stoul(s, nullptr, 16));
  float f = 0.0f;
  std::memcpy(&f, &u, sizeof(f));
  return f;
}

double ParseF64Hex(const std::string& s) {
  uint64_t u = std::stoull(s, nullptr, 16);
  double d = 0.0;
  std::memcpy(&d, &u, sizeof(d));
  return d;
}

std::string HexBytes(const std::vector<uint8_t>& bytes) {
  static constexpr char kDigits[] = "0123456789abcdef";
  if (bytes.empty()) return "-";
  std::string result;
  result.reserve(bytes.size() * 2);
  for (uint8_t b : bytes) {
    result += kDigits[b >> 4];
    result += kDigits[b & 15];
  }
  return result;
}

// Deterministic LCG matching the Rust test generator.
uint32_t NextU32(uint64_t& state) {
  state = state * 6364136223846793005ULL + 1442695040888963407ULL;
  return static_cast<uint32_t>(state >> 32);
}

// Generates deterministic linear-sRGB values in [0, 1] with edges and gradients.
void FillLinearImage(jxl::Image3F& img, uint64_t seed) {
  uint64_t s = seed;
  const size_t xs = img.xsize();
  const size_t ys = img.ysize();
  for (size_t c = 0; c < 3; ++c) {
    for (size_t y = 0; y < ys; ++y) {
      float* row = img.PlaneRow(c, y);
      for (size_t x = 0; x < xs; ++x) {
        uint32_t r = NextU32(s);
        float base = static_cast<float>(r & 0xFFFF) * (1.0f / 65535.0f);
        if (((x >> 2) + (y >> 2)) & 1) {
          base = base * 0.5f + 0.25f * static_cast<float>(c);
        }
        row[x] = base;
      }
    }
  }
}

void HandleButteraugliDiffmap(std::istringstream& in, JxlMemoryManager* mm) {
  size_t xs = 0, ys = 0;
  std::string it_hex, hf_hex, xmul_hex;
  uint64_t seed0 = 0, seed1 = 0;
  in >> xs >> ys >> it_hex >> hf_hex >> xmul_hex >> seed0 >> seed1;
  auto rgb0_or = jxl::Image3F::Create(mm, xs, ys);
  auto rgb1_or = jxl::Image3F::Create(mm, xs, ys);
  if (!rgb0_or.ok() || !rgb1_or.ok()) {
    std::cout << "err";
    return;
  }
  jxl::Image3F rgb0 = std::move(rgb0_or).value_();
  jxl::Image3F rgb1 = std::move(rgb1_or).value_();
  FillLinearImage(rgb0, seed0);
  FillLinearImage(rgb1, seed1);
  jxl::ButteraugliParams params;
  params.intensity_target = ParseF32Hex(it_hex);
  params.hf_asymmetry = ParseF32Hex(hf_hex);
  params.xmul = ParseF32Hex(xmul_hex);
  jxl::ImageF diffmap;
  double diffvalue = 0.0;
  jxl::Status st = jxl::ButteraugliInterface(rgb0, rgb1, params, diffmap, diffvalue);
  std::cout << static_cast<int>(st.code()) << ' ' << HexF64(diffvalue);
  if (st) {
    for (size_t y = 0; y < diffmap.ysize(); ++y) {
      const float* row = diffmap.Row(y);
      for (size_t x = 0; x < diffmap.xsize(); ++x) {
        std::cout << ' ' << HexF32(row[x]);
      }
    }
  }
}

void HandleSeparable5(std::istringstream& in, JxlMemoryManager* mm) {
  size_t xs = 0, ys = 0;
  uint64_t seed = 0;
  std::string w0_hex, w1_hex, w2_hex;
  in >> xs >> ys >> seed >> w0_hex >> w1_hex >> w2_hex;
  auto img_or = jxl::ImageF::Create(mm, xs, ys);
  auto out_or = jxl::ImageF::Create(mm, xs, ys);
  if (!img_or.ok() || !out_or.ok()) {
    std::cout << "err";
    return;
  }
  jxl::ImageF img = std::move(img_or).value_();
  jxl::ImageF out = std::move(out_or).value_();
  uint64_t s = seed;
  for (size_t y = 0; y < ys; ++y) {
    float* row = img.Row(y);
    for (size_t x = 0; x < xs; ++x) {
      row[x] = static_cast<float>(static_cast<int32_t>(NextU32(s) & 0xFFFF) - 32768) * (1.0f / 4096.0f);
    }
  }
  float w0 = ParseF32Hex(w0_hex);
  float w1 = ParseF32Hex(w1_hex);
  float w2 = ParseF32Hex(w2_hex);
  jxl::WeightsSeparable5 weights = {
      {HWY_REP4(w0), HWY_REP4(w1), HWY_REP4(w2)},
      {HWY_REP4(w0), HWY_REP4(w1), HWY_REP4(w2)},
  };
  jxl::Status st = jxl::Separable5(img, jxl::Rect(img), weights, nullptr, &out);
  std::cout << static_cast<int>(st.code());
  if (st) {
    for (size_t y = 0; y < ys; ++y) {
      const float* row = out.Row(y);
      for (size_t x = 0; x < xs; ++x) {
        std::cout << ' ' << HexF32(row[x]);
      }
    }
  }
}

void HandleLinalgDiag(std::istringstream& in) {
  std::string a00, a01, a10, a11;
  in >> a00 >> a01 >> a10 >> a11;
  jxl::Matrix2x2 A = {{{ParseF64Hex(a00), ParseF64Hex(a01)},
                       {ParseF64Hex(a10), ParseF64Hex(a11)}}};
  jxl::Vector2 d = {};
  jxl::Matrix2x2 U = {};
  jxl::ConvertToDiagonal(A, d, U);
  std::cout << HexF64(d[0]) << ' ' << HexF64(d[1]) << ' '
            << HexF64(U[0][0]) << ' ' << HexF64(U[0][1]) << ' '
            << HexF64(U[1][0]) << ' ' << HexF64(U[1][1]);
}

struct SimpleQuadraticFunction {
  using ArrayType = jxl::optimize::Array<double, 2>;
  explicit SimpleQuadraticFunction(const ArrayType& w0) : w_min(w0) {}
  double Compute(const ArrayType& w, ArrayType* df) const {
    ArrayType dw = w - w_min;
    *df = -2.0 * dw;
    return dw * dw;
  }
  ArrayType w_min;
};

struct PowerFunction {
  explicit PowerFunction(const std::vector<double>& x0,
                         const std::vector<double>& y0)
      : x(x0), y(y0) {}
  using ArrayType = jxl::optimize::Array<double, 3>;
  double Compute(const ArrayType& w, ArrayType* df) const {
    double loss_function = 0;
    (*df)[0] = 0;
    (*df)[1] = 0;
    (*df)[2] = 0;
    for (size_t ind = 0; ind < y.size(); ++ind) {
      if (x[ind] != 0) {
        double l_f = y[ind] - (w[0] * std::pow(x[ind], w[1]) + w[2]);
        (*df)[0] += 2.0 * l_f * std::pow(x[ind], w[1]);
        (*df)[1] += 2.0 * l_f * w[0] * std::pow(x[ind], w[1]) * std::log(x[ind]);
        (*df)[2] += 2.0 * l_f * 1;
        loss_function += l_f * l_f;
      }
    }
    return loss_function;
  }
  std::vector<double> x;
  std::vector<double> y;
};

void HandleOptimize(std::istringstream& in) {
  int case_id = 0;
  std::string prec_hex;
  size_t max_iter = 0;
  in >> case_id >> prec_hex >> max_iter;
  double prec = ParseF64Hex(prec_hex);
  if (case_id == 0) {
    SimpleQuadraticFunction::ArrayType w_min;
    w_min[0] = 1.0;
    w_min[1] = 2.0;
    SimpleQuadraticFunction f(w_min);
    SimpleQuadraticFunction::ArrayType w(0.0);
    w = jxl::optimize::OptimizeWithScaledConjugateGradientMethod(f, w, prec, max_iter);
    std::cout << HexF64(w[0]) << ' ' << HexF64(w[1]);
  } else {
    std::vector<double> x(10), y(10);
    for (int i = 0; i < 10; ++i) {
      x[i] = 1.0 * i;
      y[i] = 2.0 * std::pow(x[i], 3) + 5.0;
    }
    PowerFunction f(x, y);
    PowerFunction::ArrayType w(0.0);
    w = jxl::optimize::OptimizeWithScaledConjugateGradientMethod(f, w, prec, max_iter);
    std::cout << HexF64(w[0]) << ' ' << HexF64(w[1]) << ' ' << HexF64(w[2]);
  }
}

void HandlePhotonNoise(std::istringstream& in) {
  size_t xs = 0, ys = 0;
  std::string iso_hex;
  in >> xs >> ys >> iso_hex;
  float iso = ParseF32Hex(iso_hex);
  jxl::NoiseParams np = jxl::SimulatePhotonNoise(xs, ys, iso);
  for (size_t i = 0; i < jxl::NoiseParams::kNumNoisePoints; ++i) {
    if (i) std::cout << ' ';
    std::cout << HexF32(np.lut[i]);
  }
}

void HandleInternalVarDct(std::istringstream& in, JxlMemoryManager* mm) {
  int mode = 0;
  size_t xs = 0, ys = 0;
  int effort = 7;
  std::string dist_hex;
  uint64_t seed = 0;
  in >> mode >> xs >> ys >> effort >> dist_hex >> seed;

  jxl::CompressParams cparams;
  cparams.speed_tier = static_cast<jxl::SpeedTier>(10 - effort);
  cparams.butteraugli_distance = ParseF32Hex(dist_hex);
  std::vector<jxl::QuantizedSpline> qsplines;
  std::vector<jxl::Spline::Point> spoints;

  if (mode == 0 || mode == 4) {
    cparams.max_error_mode = true;
    cparams.max_error[0] = 0.01f;
    cparams.max_error[1] = 0.02f;
    cparams.max_error[2] = 0.03f;
    if (mode == 4) {
      cparams.disable_perceptual_optimizations = true;
    }
  } else if (mode == 1) {
    cparams.manual_noise = {0.002f, 0.005f, 0.008f, 0.010f,
                            0.012f, 0.015f, 0.018f, 0.020f};
  } else if (mode == 2) {
    cparams.manual_xyb_factors = {1.0f, 1.0f, 1.0f};
  } else if (mode == 3) {
    jxl::Spline spline{};
    spline.control_points = {{4.0f, 4.0f}, {12.0f, 8.0f}, {20.0f, 16.0f}};
    spline.color_dct[0][0] = 0.1f;
    spline.color_dct[1][0] = 0.5f;
    spline.color_dct[2][0] = 0.2f;
    spline.sigma_dct[0] = 2.0f;
    auto qs_or = jxl::QuantizedSpline::Create(spline, 0, 0.0f, 1.0f);
    if (!qs_or.ok()) {
      std::cout << "err";
      return;
    }
    qsplines.push_back(std::move(qs_or).value_());
    spoints.push_back(spline.control_points[0]);
    cparams.custom_splines = {jxl::Span<const jxl::QuantizedSpline>(qsplines),
                              jxl::Span<const jxl::Spline::Point>(spoints)};
  }

  jxl::CodecMetadata metadata;
  if (!metadata.size.Set(xs, ys)) {
    std::cout << "err";
    return;
  }
  metadata.m.SetUintSamples(8);
  metadata.m.color_encoding = jxl::ColorEncoding::SRGB(/*is_gray=*/false);
  metadata.m.xyb_encoded = true;

  std::vector<uint8_t> pixels(xs * ys * 3);
  uint64_t s = seed;
  for (size_t i = 0; i < pixels.size(); ++i) {
    pixels[i] = static_cast<uint8_t>(NextU32(s) & 0xFF);
  }

  jxl::JxlEncoderChunkedFrameAdapter frame_data(xs, ys, 0);
  JxlPixelFormat fmt{3, JXL_TYPE_UINT8, JXL_NATIVE_ENDIAN, 0};
  if (!frame_data.SetFromBuffer(0, pixels.data(), pixels.size(), fmt)) {
    std::cout << "err";
    return;
  }

  jxl::FrameInfo frame_info;
  frame_info.is_last = true;

  JxlEncoderOutputProcessorWrapper output(mm);
  jxl::Status st = jxl::EncodeFrame(mm, cparams, frame_info, &metadata,
                                    frame_data, *JxlGetDefaultCms(), nullptr,
                                    &output, nullptr, nullptr);
  if (!st) {
    std::cout << static_cast<int>(st.code()) << " -";
    return;
  }
  if (!output.SetFinalizedPosition()) {
    std::cout << "err";
    return;
  }
  std::vector<uint8_t> bytes;
  if (!output.CopyOutput(bytes)) {
    std::cout << "err";
    return;
  }
  std::cout << "0 " << HexBytes(bytes);
}

}  // namespace

bool EncoderVarDctAllCommand(const std::string& command, std::istringstream& in,
                             JxlMemoryManager* mm) {
  if (command == "butteraugli-diffmap") {
    HandleButteraugliDiffmap(in, mm);
    return true;
  }
  if (command == "enc-separable5") {
    HandleSeparable5(in, mm);
    return true;
  }
  if (command == "enc-linalg-diag") {
    HandleLinalgDiag(in);
    return true;
  }
  if (command == "enc-optimize") {
    HandleOptimize(in);
    return true;
  }
  if (command == "enc-photon-noise") {
    HandlePhotonNoise(in);
    return true;
  }
  if (command == "enc-internal-vardct") {
    HandleInternalVarDct(in, mm);
    return true;
  }
  return false;
}
