// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.
// Public-headers-only observation driver for the public encoder C ABI:
// replays `epub-run` caller histories using ONLY the pinned public headers
// (`<jxl/encode.h>`, `<jxl/stats.h>`, `<jxl/cms.h>`,
// `<jxl/thread_parallel_runner.h>`, `<jxl/resizable_parallel_runner.h>`).
// Included by `decoder_abi.cc` so both `jxl_abi_original` (linked against
// upstream `libjxl`) and `jxl_abi_rust` (linked against Rust `libjxl_abi.a`)
// execute the exact same encoder C ABI histories.
#ifndef LIBJXL_RS_ORACLE_ENCODER_PUBLIC_DRIVER_H_
#define LIBJXL_RS_ORACLE_ENCODER_PUBLIC_DRIVER_H_

#include <jxl/cms.h>
#include <jxl/codestream_header.h>
#include <jxl/color_encoding.h>
#include <jxl/encode.h>
#include <jxl/memory_manager.h>
#include <jxl/resizable_parallel_runner.h>
#include <jxl/stats.h>
#include <jxl/thread_parallel_runner.h>
#include <jxl/types.h>

#include <algorithm>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <fstream>
#include <map>
#include <memory>
#include <mutex>
#include <ostream>
#include <sstream>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include "decoder_public_driver.h"
#include "encoder_streaming.h"

namespace encoder_public {

using decoder_public::Bytes;
using decoder_public::F32;
using decoder_public::F64;
using decoder_public::Hex;
using decoder_public::Unhex;

inline std::vector<std::string> Split(const std::string& arg) {
  std::vector<std::string> fields;
  std::istringstream in(arg);
  std::string field;
  while (std::getline(in, field, ',')) fields.push_back(field);
  return fields;
}

inline float FloatBits(const std::string& field) {
  uint32_t bits = uint32_t(std::stoul(field));
  float value;
  memcpy(&value, &bits, 4);
  return value;
}

inline uint64_t Digest(const uint8_t* data, size_t size) {
  uint64_t h = 14695981039346656037ull;
  for (size_t i = 0; i < size; ++i) {
    h ^= data[i];
    h *= 1099511628211ull;
  }
  return h;
}

struct Allocator {
  std::mutex mu;
  size_t calls = 0, fail = 0, next = 0;
  std::map<void*, size_t> live;
  std::vector<std::string> events;
  static void* Alloc(void* opaque, size_t size) {
    auto& a = *static_cast<Allocator*>(opaque);
    std::lock_guard<std::mutex> lock(a.mu);
    ++a.calls;
    a.events.push_back("A");
    if (a.calls == a.fail) return nullptr;
    void* p = std::malloc(size);
    if (p) a.live[p] = ++a.next;
    return p;
  }
  static void Free(void* opaque, void* p) {
    auto& a = *static_cast<Allocator*>(opaque);
    std::lock_guard<std::mutex> lock(a.mu);
    size_t id = p ? a.live.at(p) : 0;
    a.events.push_back("F" + std::to_string(id));
    a.live.erase(p);
    std::free(p);
  }
};

struct FakeRunner {
  uint64_t seed;
  size_t num_threads;
};

inline JxlParallelRetCode FakeParallelRunnerFn(void* runner_opaque, void* jpegxl_opaque,
                                               JxlParallelRunInit init,
                                               JxlParallelRunFunction func,
                                               uint32_t start_range, uint32_t end_range) {
  auto* fr = static_cast<FakeRunner*>(runner_opaque);
  if (init(jpegxl_opaque, fr->num_threads) != JXL_PARALLEL_RET_SUCCESS) {
    return JXL_PARALLEL_RET_RUNNER_ERROR;
  }
  uint32_t count = end_range - start_range;
  std::vector<uint32_t> order(count);
  for (uint32_t i = 0; i < count; ++i) order[i] = start_range + i;
  uint64_t state = fr->seed ^ (uint64_t(start_range) << 32) ^ uint64_t(end_range);
  if (state == 0) state = 0x9e3779b97f4a7c15ull;
  for (uint32_t i = count; i > 1; --i) {
    state ^= state << 13;
    state ^= state >> 7;
    state ^= state << 17;
    uint32_t j = uint32_t(state % i);
    std::swap(order[i - 1], order[j]);
  }
  for (uint32_t idx : order) {
    func(jpegxl_opaque, idx, idx % fr->num_threads);
  }
  return JXL_PARALLEL_RET_SUCCESS;
}

inline std::string Blend(const JxlBlendInfo& b) {
  std::ostringstream o;
  o << b.blendmode << '.' << b.source << '.' << b.alpha << '.' << b.clamp;
  return o.str();
}

inline std::string BasicInfo(const JxlBasicInfo& info, bool padding_defined) {
  std::ostringstream o;
  o << info.have_container << ',' << info.xsize << ',' << info.ysize << ','
    << info.bits_per_sample << ',' << info.exponent_bits_per_sample << ','
    << F32(info.intensity_target) << ',' << F32(info.min_nits) << ','
    << info.relative_to_max_display << ',' << F32(info.linear_below) << ','
    << info.uses_original_profile << ',' << info.have_preview << ',' << info.have_animation
    << ',' << info.orientation << ',' << info.num_color_channels << ','
    << info.num_extra_channels << ',' << info.alpha_bits << ',' << info.alpha_exponent_bits
    << ',' << info.alpha_premultiplied << ',' << info.preview.xsize << ',' << info.preview.ysize
    << ',' << info.animation.tps_numerator << ',' << info.animation.tps_denominator << ','
    << info.animation.num_loops << ',' << info.animation.have_timecodes << ','
    << info.intrinsic_xsize << ',' << info.intrinsic_ysize << ','
    << (padding_defined ? Hex(Bytes(info.padding, sizeof(info.padding))) : "~");
  return o.str();
}

inline std::string Encoding(const JxlColorEncoding& c) {
  std::ostringstream o;
  o << c.color_space << '.' << c.white_point << '.' << F64(c.white_point_xy[0]) << '.'
    << F64(c.white_point_xy[1]) << '.' << c.primaries << '.' << F64(c.primaries_red_xy[0]) << '.'
    << F64(c.primaries_red_xy[1]) << '.' << F64(c.primaries_green_xy[0]) << '.'
    << F64(c.primaries_green_xy[1]) << '.' << F64(c.primaries_blue_xy[0]) << '.'
    << F64(c.primaries_blue_xy[1]) << '.' << c.transfer_function << '.' << F64(c.gamma) << '.'
    << c.rendering_intent;
  return o.str();
}

inline JxlPixelFormat Format(const std::vector<std::string>& f, size_t at) {
  return JxlPixelFormat{uint32_t(std::stoul(f[at])), JxlDataType(std::stoul(f[at + 1])),
                        JxlEndianness(std::stoul(f[at + 2])), size_t(std::stoul(f[at + 3]))};
}

class Driver {
 public:
  explicit Driver(std::ostream& out) : out_(out) {}
  ~Driver() {
    if (enc_) JxlEncoderDestroy(enc_);
    for (JxlEncoderStats* s : stats_) {
      if (s) JxlEncoderStatsDestroy(s);
    }
    for (const auto& runner : runners_) {
      if (runner.first == 2) {
        JxlResizableParallelRunnerDestroy(runner.second);
      } else if (runner.first == 3) {
        delete static_cast<FakeRunner*>(runner.second);
      } else {
        JxlThreadParallelRunnerDestroy(runner.second);
      }
    }
  }

  bool Create(int mm, size_t fail) {
    if (mm == 3) {
      throw std::runtime_error("mm=3 internal object-size logging is not part of the public C ABI");
    }
    allocator_.fail = fail;
    print_events_ = mm == 1;
    JxlMemoryManager manager{&allocator_, Allocator::Alloc, Allocator::Free};
    enc_ = JxlEncoderCreate(mm ? &manager : nullptr);
    out_ << "create:" << (enc_ ? 1 : 0);
    return enc_ != nullptr;
  }

  void Destroy() {
    JxlEncoderDestroy(enc_);
    enc_ = nullptr;
    out_ << " E";
    if (print_events_) {
      for (const auto& e : allocator_.events) out_ << ' ' << e;
    }
  }

  void Op(const std::string& op) {
    char kind = op[0];
    std::string arg = op.substr(1);
    std::vector<std::string> f = Split(arg);
    out_ << ' ' << kind << ':' << Result(kind, arg, f) << '/' << JxlEncoderGetError(enc_);
  }

 private:
  JxlEncoderFrameSettings* Settings(const std::string& index) {
    return settings_.at(std::stoul(index));
  }

  JxlEncoderStatus SetRunner(const std::string& arg) {
    if (arg == "0") return JxlEncoderSetParallelRunner(enc_, nullptr, nullptr);
    if (arg.size() < 2) throw std::runtime_error("encoder runner");
    if (arg[0] == 'f') {
      auto parts = Split(arg.substr(1));
      auto* runner = new FakeRunner{std::stoull(parts.at(0)), std::stoul(parts.at(1))};
      runners_.emplace_back(3, runner);
      return JxlEncoderSetParallelRunner(enc_, FakeParallelRunnerFn, runner);
    }
    if (arg[0] != 't' && arg[0] != 'r') {
      throw std::runtime_error("encoder runner");
    }
    size_t threads = std::stoul(arg.substr(1));
    if (arg[0] == 'r') {
      void* runner = JxlResizableParallelRunnerCreate(nullptr);
      runners_.emplace_back(2, runner);
      JxlResizableParallelRunnerSetThreads(runner, threads);
      return JxlEncoderSetParallelRunner(enc_, JxlResizableParallelRunner, runner);
    }
    void* runner = JxlThreadParallelRunnerCreate(nullptr, threads);
    runners_.emplace_back(1, runner);
    return JxlEncoderSetParallelRunner(enc_, JxlThreadParallelRunner, runner);
  }

  static void DebugImageCb(void* opaque, const char* label, size_t xsize, size_t ysize,
                           const JxlColorEncoding* color, const uint16_t* pixels) {
    auto& log = *static_cast<std::vector<std::string>*>(opaque);
    const auto* bytes = reinterpret_cast<const uint8_t*>(pixels);
    size_t byte_len = 3 * xsize * ysize * 2;
    std::ostringstream o;
    o << (label ? label : "") << ',' << xsize << ',' << ysize << ',' << Encoding(*color) << ','
      << Digest(bytes, byte_len);
    log.push_back(o.str());
  }

  std::string Result(char kind, const std::string& arg, const std::vector<std::string>& f) {
    std::ostringstream o;
    switch (kind) {
      case 'V': o << JxlEncoderVersion(); break;
      case 'x': {
        JxlEncoderReset(enc_);
        settings_.clear();
        o << 0;
        break;
      }
      case 'e': o << JxlEncoderGetError(enc_); break;
      case '@': o << SetRunner(arg); break;
      case 'B': {
        JxlBasicInfo info;
        memset(&info, 0, sizeof(info));
        JxlEncoderInitBasicInfo(&info);
        for (const auto& field : f) {
          auto colon = field.find(':');
          std::string key = field.substr(0, colon);
          uint32_t v = uint32_t(std::stoul(field.substr(colon + 1)));
          float fv;
          memcpy(&fv, &v, 4);
          if (key == "w") info.xsize = v;
          else if (key == "h") info.ysize = v;
          else if (key == "bits") info.bits_per_sample = v;
          else if (key == "exp") info.exponent_bits_per_sample = v;
          else if (key == "it") info.intensity_target = fv;
          else if (key == "mn") info.min_nits = fv;
          else if (key == "rel") info.relative_to_max_display = int(v);
          else if (key == "lb") info.linear_below = fv;
          else if (key == "orig") info.uses_original_profile = int(v);
          else if (key == "prev") info.have_preview = int(v);
          else if (key == "anim") info.have_animation = int(v);
          else if (key == "or") info.orientation = JxlOrientation(v);
          else if (key == "c") info.num_color_channels = v;
          else if (key == "ec") info.num_extra_channels = v;
          else if (key == "ab") info.alpha_bits = v;
          else if (key == "aexp") info.alpha_exponent_bits = v;
          else if (key == "apre") info.alpha_premultiplied = int(v);
          else if (key == "px") info.preview.xsize = v;
          else if (key == "py") info.preview.ysize = v;
          else if (key == "ix") info.intrinsic_xsize = v;
          else if (key == "iy") info.intrinsic_ysize = v;
          else if (key == "tn") info.animation.tps_numerator = v;
          else if (key == "td") info.animation.tps_denominator = v;
          else if (key == "nl") info.animation.num_loops = v;
          else if (key == "tc") info.animation.have_timecodes = int(v);
          else if (key == "cont") info.have_container = int(v);
          else if (key == "pad") info.padding[v % sizeof(info.padding)] = uint8_t(v >> 8);
          else throw std::runtime_error("basic info key");
        }
        o << JxlEncoderSetBasicInfo(enc_, &info);
        break;
      }
      case 'I': {
        JxlBasicInfo info;
        memset(&info, 0xA5, sizeof(info));
        JxlEncoderInitBasicInfo(&info);
        JxlFrameHeader header;
        memset(&header, 0xA5, sizeof(header));
        JxlEncoderInitFrameHeader(&header);
        JxlBlendInfo blend;
        memset(&blend, 0xA5, sizeof(blend));
        JxlEncoderInitBlendInfo(&blend);
        JxlExtraChannelInfo ec;
        memset(&ec, 0xA5, sizeof(ec));
        JxlEncoderInitExtraChannelInfo(JxlExtraChannelType(std::stoul(arg)), &ec);
        o << 0 << ';' << BasicInfo(info, true) << ';' << header.duration << ',' << header.timecode << ','
          << header.name_length << ',' << header.is_last << ',' << header.layer_info.have_crop
          << ',' << header.layer_info.crop_x0 << ',' << header.layer_info.crop_y0 << ','
          << header.layer_info.xsize << ',' << header.layer_info.ysize << ','
          << Blend(header.layer_info.blend_info) << ',' << header.layer_info.save_as_reference
          << ';' << Blend(blend) << ';' << ec.type << ',' << ec.bits_per_sample << ','
          << ec.exponent_bits_per_sample << ',' << ec.dim_shift << ',' << ec.name_length << ','
          << ec.alpha_premultiplied;
        for (float v : ec.spot_color) o << ',' << F32(v);
        o << ',' << ec.cfa_channel;
        break;
      }
      case 'K': {
        JxlExtraChannelInfo ec;
        memset(&ec, 0, sizeof(ec));
        ec.type = JxlExtraChannelType(std::stoul(f[1]));
        ec.bits_per_sample = uint32_t(std::stoul(f[2]));
        ec.exponent_bits_per_sample = uint32_t(std::stoul(f[3]));
        ec.dim_shift = uint32_t(std::stoul(f[4]));
        ec.alpha_premultiplied = int(std::stoul(f[5]));
        ec.cfa_channel = uint32_t(std::stoul(f[6]));
        for (int i = 0; i < 4; ++i) ec.spot_color[i] = FloatBits(f[7 + i]);
        o << JxlEncoderSetExtraChannelInfo(enc_, std::stoul(f[0]), &ec);
        break;
      }
      case 'n': {
        std::vector<uint8_t> name = Unhex(f[1]);
        name.push_back(0);
        o << JxlEncoderSetExtraChannelName(enc_, std::stoul(f[0]),
                                           reinterpret_cast<const char*>(name.data()),
                                           name.size() - 1);
        break;
      }
      case 'C': {
        JxlColorEncoding color = decoder_public::ParseEncoding(arg);
        o << JxlEncoderSetColorEncoding(enc_, &color);
        break;
      }
      case 'G':
      case 'g': {
        JxlColorEncoding color;
        memset(&color, 0, sizeof(color));
        if (kind == 'G') JxlColorEncodingSetToSRGB(&color, int(std::stoul(arg)));
        else JxlColorEncodingSetToLinearSRGB(&color, int(std::stoul(arg)));
        o << JxlEncoderSetColorEncoding(enc_, &color);
        break;
      }
      case 'T': {
        JxlColorEncoding color;
        memset(&color, 0xA5, sizeof(color));
        JxlColorEncodingSetToSRGB(&color, int(std::stoul(arg)));
        o << 0 << ';' << Encoding(color);
        memset(&color, 0xA5, sizeof(color));
        JxlColorEncodingSetToLinearSRGB(&color, int(std::stoul(arg)));
        o << ';' << Encoding(color);
        break;
      }
      case 'Q': {
        std::vector<uint8_t> icc = Unhex(arg);
        o << JxlEncoderSetICCProfile(enc_, icc.empty() ? nullptr : icc.data(), icc.size());
        break;
      }
      case 'L': o << JxlEncoderSetCodestreamLevel(enc_, std::stoi(arg)); break;
      case 'l': o << JxlEncoderGetRequiredCodestreamLevel(enc_); break;
      case 'U': o << JxlEncoderUseContainer(enc_, std::stoi(arg)); break;
      case 'J': o << JxlEncoderStoreJPEGMetadata(enc_, std::stoi(arg)); break;
      case 'X': o << JxlEncoderUseBoxes(enc_); break;
      case 'A': JxlEncoderAllowExpertOptions(enc_); o << 0; break;
      case 'M': JxlEncoderSetCms(enc_, *JxlGetDefaultCms()); o << 0; break;
      case 'u':
        o << JxlEncoderSetUpsamplingMode(enc_, std::stoll(f[0]), std::stoll(f[1]));
        break;
      case 's': {
        const JxlEncoderFrameSettings* source = arg == "-" ? nullptr : Settings(arg);
        JxlEncoderFrameSettings* created = JxlEncoderFrameSettingsCreate(enc_, source);
        if (created) {
          o << settings_.size();
          settings_.push_back(created);
        } else {
          o << '-';
        }
        break;
      }
      case 'o':
        o << JxlEncoderFrameSettingsSetOption(Settings(f[0]),
                                              JxlEncoderFrameSettingId(std::stoul(f[1])),
                                              std::stoll(f[2]));
        break;
      case 'f':
        o << JxlEncoderFrameSettingsSetFloatOption(
            Settings(f[0]), JxlEncoderFrameSettingId(std::stoul(f[1])), FloatBits(f[2]));
        break;
      case 'd': o << JxlEncoderSetFrameDistance(Settings(f[0]), FloatBits(f[1])); break;
      case 'D':
        o << JxlEncoderSetExtraChannelDistance(Settings(f[0]), std::stoul(f[1]), FloatBits(f[2]));
        break;
      case 'q': o << F32(JxlEncoderDistanceFromQuality(FloatBits(arg))); break;
      case 'y': o << JxlEncoderSetFrameLossless(Settings(f[0]), std::stoi(f[1])); break;
      case 'h': {
        JxlFrameHeader h;
        memset(&h, 0, sizeof(h));
        JxlEncoderInitFrameHeader(&h);
        std::vector<int64_t> v;
        for (size_t i = 1; i < f.size(); ++i) v.push_back(std::stoll(f[i]));
        if (v.size() != 14) throw std::runtime_error("frame header fields");
        h.duration = uint32_t(v[0]);
        h.timecode = uint32_t(v[1]);
        h.name_length = uint32_t(v[2]);
        h.is_last = int(v[3]);
        h.layer_info.have_crop = int(v[4]);
        h.layer_info.crop_x0 = int32_t(v[5]);
        h.layer_info.crop_y0 = int32_t(v[6]);
        h.layer_info.xsize = uint32_t(v[7]);
        h.layer_info.ysize = uint32_t(v[8]);
        h.layer_info.blend_info.blendmode = JxlBlendMode(v[9]);
        h.layer_info.blend_info.source = uint32_t(v[10]);
        h.layer_info.blend_info.alpha = uint32_t(v[11]);
        h.layer_info.blend_info.clamp = int(v[12]);
        h.layer_info.save_as_reference = uint32_t(v[13]);
        o << JxlEncoderSetFrameHeader(Settings(f[0]), &h);
        break;
      }
      case 't': {
        JxlBlendInfo b{JxlBlendMode(std::stoul(f[2])), uint32_t(std::stoul(f[3])),
                       uint32_t(std::stoul(f[4])), int(std::stoul(f[5]))};
        o << JxlEncoderSetExtraChannelBlendInfo(Settings(f[0]), std::stoul(f[1]), &b);
        break;
      }
      case 'N': {
        if (f[1] == "~") {
          o << JxlEncoderSetFrameName(Settings(f[0]), nullptr);
        } else {
          std::vector<uint8_t> name = Unhex(f[1]);
          name.push_back(0);
          o << JxlEncoderSetFrameName(Settings(f[0]), reinterpret_cast<const char*>(name.data()));
        }
        break;
      }
      case 'W': {
        JxlBitDepth depth{JxlBitDepthType(std::stoul(f[1])), uint32_t(std::stoul(f[2])),
                          uint32_t(std::stoul(f[3]))};
        o << JxlEncoderSetFrameBitDepth(Settings(f[0]), &depth);
        break;
      }
      case 'a': {
        JxlPixelFormat format = Format(f, 1);
        bool null = f[5] == "~";
        size_t size = null ? 0 : std::stoul(f[5]);
        size_t alpha_c = format.num_channels == 2 || format.num_channels == 4
                             ? format.num_channels - 1
                             : kNoAlpha;
        std::vector<uint8_t> pixels =
            f.size() > 6 && f[6][0] != 'x'
                ? Content(size, format, std::stoul(f[6]), std::stoul(f[7]), std::stoul(f[8]),
                          alpha_c)
                : Pattern(size, 7, FloatFormat(format));
        if (f.size() > 6 && f[6][0] == 'x') {
          pixels = Unhex(f[6].substr(1));
          if (pixels.size() != size) throw std::runtime_error("pixel size");
          pixels.push_back(0);
        }
        o << JxlEncoderAddImageFrame(Settings(f[0]), &format, null ? nullptr : pixels.data(),
                                     size);
        break;
      }
      case 'j': {
        std::vector<uint8_t> jpeg;
        if (f[1] == "-") {
          // Empty input.
        } else if (!f[1].empty() && f[1][0] == '@') {
          std::ifstream in(f[1].substr(1), std::ios::binary);
          if (!in) throw std::runtime_error("cannot open jpeg fixture: " + f[1].substr(1));
          jpeg.assign(std::istreambuf_iterator<char>(in), std::istreambuf_iterator<char>());
        } else {
          jpeg = Unhex(f[1]);
        }
        o << JxlEncoderAddJPEGFrame(Settings(f[0]), jpeg.empty() ? nullptr : jpeg.data(),
                                    jpeg.size());
        break;
      }
      case 'E': {
        JxlPixelFormat format = Format(f, 1);
        bool null = f[5] == "~";
        size_t size = null ? 0 : std::stoul(f[5]);
        uint32_t index = uint32_t(std::stoul(f[6]));
        std::vector<uint8_t> pixels =
            f.size() > 7 ? Content(size, format, std::stoul(f[7]), std::stoul(f[8]),
                                   std::stoul(f[9]), 0)
                         : Pattern(size, 11 + index, FloatFormat(format));
        o << JxlEncoderSetExtraChannelBuffer(Settings(f[0]), &format,
                                             null ? nullptr : pixels.data(), size, index);
        break;
      }
      case 'O': {
        std::vector<uint8_t> type = Unhex(f[0]);
        if (type.size() != 4) throw std::runtime_error("box type");
        std::vector<uint8_t> contents = Pattern(std::stoul(f[1]), 5);
        if (f.size() > 3) {
          contents = Unhex(f[3]);
          if (contents.size() != std::stoul(f[1])) throw std::runtime_error("box contents size");
          contents.push_back(0);
        }
        o << JxlEncoderAddBox(enc_, reinterpret_cast<const char*>(type.data()), contents.data(),
                              std::stoul(f[1]), std::stoi(f[2]));
        break;
      }
      case 'F': JxlEncoderCloseFrames(enc_); o << 0; break;
      case 'Y': JxlEncoderCloseBoxes(enc_); o << 0; break;
      case 'Z': JxlEncoderCloseInput(enc_); o << 0; break;
      case 'p': {
        size_t avail = std::stoul(f[0]);
        output_.assign(avail + 1, 0xA5);
        next_out_ = output_.data();
        avail_out_ = avail;
        JxlEncoderStatus status = JxlEncoderProcessOutput(enc_, &next_out_, &avail_out_);
        o << status << ',' << (next_out_ - output_.data()) << ',' << avail_out_ << ','
          << Hex(Bytes(output_.data(), avail));
        break;
      }
      case 'P': {
        if (!compressed_started_) {
          compressed_.assign(std::stoul(f[0]), 0);
          compressed_offset_ = 0;
          compressed_started_ = true;
        }
        next_out_ = compressed_.data() + compressed_offset_;
        avail_out_ = compressed_.size() - compressed_offset_;
        size_t calls = 0;
        for (;;) {
          JxlEncoderStatus status = JxlEncoderProcessOutput(enc_, &next_out_, &avail_out_);
          compressed_offset_ = next_out_ - compressed_.data();
          o << (calls ? ":" : "") << status << '.' << compressed_offset_;
          if (status != JXL_ENC_NEED_MORE_OUTPUT || ++calls == 64) break;
          compressed_.resize(compressed_.size() * 2);
          next_out_ = compressed_.data() + compressed_offset_;
          avail_out_ = compressed_.size() - compressed_offset_;
        }
        compressed_.resize(compressed_offset_);
        o << ';' << Hex(Bytes(compressed_.data(), compressed_.size()));
        break;
      }
      case 'w': {
        processor_.schedule = uint32_t(std::stoul(f[1]));
        processor_.stop_at = std::stoul(f[2]);
        processor_.stop_kind = uint32_t(std::stoul(f[3]));
        o << JxlEncoderSetOutputProcessor(enc_, processor_.Callbacks(uint32_t(std::stoul(f[0]))));
        break;
      }
      case 'c': {
        auto source = std::make_unique<encoder_streaming::Source>();
        source->color_format = Format(f, 2);
        size_t xs = std::stoul(f[7]), ys = std::stoul(f[8]), pad = std::stoul(f[9]);
        source->xsize = xs;
        source->ysize = ys;
        source->fail_at = std::stoul(f[10]);
        source->ec_format = JxlPixelFormat{1, JxlDataType(std::stoul(f[11])),
                                           source->color_format.endianness, 0};
        uint32_t content = uint32_t(std::stoul(f[6]));
        JxlPixelFormat packed = source->color_format;
        packed.align = 0;
        size_t row = xs * encoder_streaming::Source::BytesPerPixel(packed);
        size_t alpha_c = packed.num_channels == 2 || packed.num_channels == 4
                             ? packed.num_channels - 1
                             : kNoAlpha;
        source->color = encoder_streaming::Source::Padded(
            Content(row * ys, packed, content, uint32_t(xs), uint32_t(ys), alpha_c), row, ys, pad);
        source->color_stride = row + pad;
        size_t ec_row = xs * encoder_streaming::Source::BytesPerPixel(source->ec_format);
        for (size_t i = 0; i < std::stoul(f[12]); ++i) {
          source->ec.push_back(encoder_streaming::Source::Padded(
              Content(ec_row * ys, source->ec_format, content, uint32_t(xs), uint32_t(ys), 0),
              ec_row, ys, pad));
        }
        source->ec_stride = ec_row + pad;
        JxlEncoderStatus status =
            JxlEncoderAddChunkedFrame(Settings(f[0]), int(std::stoul(f[1])), source->Callbacks());
        o << status << ';' << encoder_streaming::Compress(source->events);
        sources_.push_back(std::move(source));
        break;
      }
      case 'i': o << JxlEncoderFlushInput(enc_); break;
      case 'r': o << 0 << ';' << processor_.Report(HexOf); break;
      case '$': {
        char sub = arg[0];
        auto sf = Split(arg.substr(1));
        auto get_stats = [&](const std::string& tok) -> JxlEncoderStats* {
          return tok == "-" ? nullptr : stats_.at(std::stoul(tok));
        };
        if (sub == 'c') {
          JxlEncoderStats* st = JxlEncoderStatsCreate();
          stats_.push_back(st);
          o << (st ? 1 : 0);
        } else if (sub == 'a') {
          JxlEncoderCollectStats(Settings(sf[0]), get_stats(sf[1]));
          o << 0;
        } else if (sub == 'g') {
          const JxlEncoderStats* st = get_stats(sf[0]);
          for (int k = 0; k <= JXL_ENC_NUM_STATS; ++k) {
            if (k) o << ',';
            o << JxlEncoderStatsGet(st, static_cast<JxlEncoderStatsKey>(k));
          }
        } else if (sub == 'm') {
          JxlEncoderStatsMerge(get_stats(sf[0]), get_stats(sf[1]));
          o << 0;
        } else if (sub == 'd') {
          if (sf[0] == "-") {
            JxlEncoderStatsDestroy(nullptr);
          } else {
            size_t idx = std::stoul(sf[0]);
            JxlEncoderStatsDestroy(stats_.at(idx));
            stats_[idx] = nullptr;
          }
          o << 0;
        } else {
          throw std::runtime_error("encoder stats op");
        }
        break;
      }
      case '!': {
        char sub = arg[0];
        if (sub == 's') {
          auto df = Split(arg.substr(1));
          int enable = std::stoi(df[1]);
          JxlEncoderSetDebugImageCallback(Settings(df[0]), enable ? DebugImageCb : nullptr,
                                          enable ? &debug_images_ : nullptr);
          o << 0;
        } else if (sub == 'r') {
          o << debug_images_.size();
          for (const auto& entry : debug_images_) o << ';' << entry;
          debug_images_.clear();
        } else {
          throw std::runtime_error("encoder debug op");
        }
        break;
      }
      default: throw std::runtime_error("encoder public C ABI op");
    }
    return o.str();
  }

  static std::vector<uint8_t> Pattern(size_t size, uint32_t seed, bool floats = false) {
    std::vector<uint8_t> data(size + 1);
    for (size_t i = 0; i < data.size(); ++i) {
      uint8_t v = uint8_t((i * 13 + seed * 29 + 7) & 0xff);
      data[i] = floats ? uint8_t(0x30 | (v & 0x0f)) : v;
    }
    return data;
  }
  static constexpr size_t kNoAlpha = ~size_t(0);
  static uint32_t ContentHash(uint32_t x, uint32_t y, uint32_t c) {
    uint32_t h = x * 0x9E3779B1u ^ (y + 0x7F4A7C15u) * 0x85EBCA77u ^ (c + 1) * 0xC2B2AE3Du;
    h ^= h >> 15;
    h *= 0x2C1B3C6Du;
    h ^= h >> 12;
    return h;
  }
  static uint32_t ContentQ(uint32_t content, uint32_t x, uint32_t y, uint32_t c, uint32_t xsize,
                           uint32_t ysize) {
    auto tri = [](uint32_t t) { uint32_t m = t % 512; return m < 256 ? m : 511 - m; };
    switch (content) {
      case 1: return 300 + 200 * c;
      case 2: return (x * 700) / std::max(xsize, 1u) + (y * 300) / std::max(ysize, 1u) + c * 10;
      case 3: return ContentHash(x, y, c) % 1025;
      case 5: {
        uint32_t gx = x % 10, gy = y % 14;
        if (x < 4 || y < 4 || gx >= 7 || gy >= 10) return 960;
        uint32_t glyph = (x / 10 * 7 + y / 14 * 3) % 5;
        return ContentHash(gx, gy, glyph + 100) % 3 != 0 ? 80 + 5 * c : 960;
      }
      default: {
        uint32_t q = 150 + tri(x * 3 + y * 2 + c * 40) + tri(x * 11 / 7 + 5 * c) / 2;
        if ((x / 13 + y / 9) % 5 == 0) q += 120;
        q += ContentHash(x, y, c) % 48;
        return std::min(q, 1024u);
      }
    }
  }
  static uint32_t AlphaQ(uint32_t mode, uint32_t x, uint32_t y, uint32_t xsize) {
    switch (mode) {
      case 1: return 1024;
      case 2:
        if ((x + 2 * y) % 23 < 6) return 0;
        return std::min(1024u, 40 + (x * 1024) / std::max(xsize, 1u) + ContentHash(x, y, 9) % 32);
      default: return 200 + (x * 800) / std::max(xsize, 1u) + (y % 7) * 3;
    }
  }
  static std::vector<uint8_t> Content(size_t size, const JxlPixelFormat& format,
                                      uint32_t content, uint32_t xsize, uint32_t ysize,
                                      size_t alpha_c) {
    uint32_t alpha_mode = content / 16;
    content %= 16;
    std::vector<uint8_t> data(size + 1, 0);
    size_t bytes = format.data_type == JXL_TYPE_UINT8 ? 1
                   : format.data_type == JXL_TYPE_FLOAT ? 4
                                                        : 2;
    size_t row = size_t(xsize) * format.num_channels * bytes;
    size_t stride = format.align > 1 && row % format.align != 0
                        ? row + format.align - row % format.align
                        : row;
    bool big = format.endianness == JXL_BIG_ENDIAN;
    for (uint32_t y = 0; y < ysize; ++y) {
      for (uint32_t x = 0; x < xsize; ++x) {
        for (uint32_t c = 0; c < format.num_channels; ++c) {
          size_t at = y * stride + (size_t(x) * format.num_channels + c) * bytes;
          if (at + bytes > size) continue;
          uint32_t q = alpha_mode != 0 && c == alpha_c
                           ? AlphaQ(alpha_mode, x, y, xsize)
                           : ContentQ(content, x, y, c, xsize, ysize);
          uint32_t word;
          if (format.data_type == JXL_TYPE_UINT8) {
            word = (q * 255 + 512) / 1024;
          } else if (format.data_type == JXL_TYPE_UINT16) {
            word = (q * 65535 + 512) / 1024;
          } else if (format.data_type == JXL_TYPE_FLOAT) {
            float v = float(q) / 1024.0f;
            memcpy(&word, &v, 4);
          } else {
            if (q == 0) {
              word = 0;
            } else {
              uint32_t e = 0;
              while ((q >> (e + 1)) != 0) ++e;
              word = ((e + 5) << 10) | (((q << 10) >> e) & 0x3ff);
            }
          }
          for (size_t b = 0; b < bytes; ++b) {
            size_t shift = big ? 8 * (bytes - 1 - b) : 8 * b;
            data[at + b] = uint8_t(word >> shift);
          }
        }
      }
    }
    return data;
  }
  static bool FloatFormat(const JxlPixelFormat& format) {
    return format.data_type == JXL_TYPE_FLOAT || format.data_type == JXL_TYPE_FLOAT16;
  }

  static std::string HexOf(const uint8_t* data, size_t size) { return Hex(Bytes(data, size)); }
  encoder_streaming::Processor processor_;
  std::vector<std::unique_ptr<encoder_streaming::Source>> sources_;
  std::ostream& out_;
  JxlEncoder* enc_ = nullptr;
  Allocator allocator_;
  bool print_events_ = false;
  std::vector<JxlEncoderFrameSettings*> settings_;
  std::vector<std::pair<int, void*>> runners_;
  std::vector<JxlEncoderStats*> stats_;
  std::vector<std::string> debug_images_;
  std::vector<uint8_t> compressed_;
  size_t compressed_offset_ = 0;
  bool compressed_started_ = false;
  std::vector<uint8_t> output_;
  uint8_t* next_out_ = nullptr;
  size_t avail_out_ = 0;
};

inline void RunHistory(std::istringstream& in, std::ostream& out) {
  int manager;
  size_t fail;
  in >> manager >> fail;
  Driver driver(out);
  std::string op;
  if (driver.Create(manager, fail)) {
    while (in >> op) driver.Op(op);
    driver.Destroy();
  } else {
    while (in >> op) {
    }
  }
  if (!in.eof()) throw std::runtime_error("encoder public C ABI parse");
  in.clear();
}

}  // namespace encoder_public

#endif  // LIBJXL_RS_ORACLE_ENCODER_PUBLIC_DRIVER_H_
