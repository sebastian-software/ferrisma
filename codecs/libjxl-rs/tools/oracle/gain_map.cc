// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.
// Protocol adapter for the pinned gain map bundle API. The three functions
// are the unmodified lib/extras/gain_map.cc, compiled into this oracle as its
// own source file because the pinned original builds it into its extras
// library, not into the codec archive. The adapter only builds the inputs and
// prints what the original left in the outputs.
#include <jxl/color_encoding.h>
#include <jxl/gain_map.h>
#include <jxl/types.h>

#include <cinttypes>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <iostream>
#include <sstream>
#include <stdexcept>
#include <string>
#include <vector>

#include "lib/jxl/base/span.h"
#include "lib/jxl/color_encoding_internal.h"
#include "lib/jxl/enc_aux_out.h"
#include "lib/jxl/enc_bit_writer.h"
#include "lib/jxl/enc_icc_codec.h"
#include "lib/jxl/memory_manager_internal.h"

std::string Hex(jxl::Bytes);
std::vector<uint8_t> Unhex(const std::string&);

// The Rust port replaces gain_map.cc's FixedSizeMemoryManager by a native
// allocation. That is unobservable while the manager grants the BitWriter's
// one request: PaddedBytes' minimum capacity of 64 bytes plus its 8 bytes of
// padding plus AlignedMemory's kAlias, against the manager's limit of
// sizeof(jxl::ColorEncoding) + kAlias.
static_assert(sizeof(jxl::ColorEncoding) >= 64 + 8,
              "gain_map.cc's fixed-size manager would refuse the BitWriter");

namespace {

// Values that no parsed or computed output takes, to show what was assigned.
constexpr size_t kUnassigned = 0xfeedface;
constexpr uint8_t kUnwritten = 0xa5;

double Double(std::istringstream& in) {
  std::string token;
  in >> token;
  if (token.size() != 17 || token[0] != 'd') {
    throw std::runtime_error("gain map double token");
  }
  uint64_t bits = std::stoull(token.substr(1), nullptr, 16);
  double value;
  memcpy(&value, &bits, sizeof(value));
  return value;
}

std::string Double(double value) {
  uint64_t bits;
  memcpy(&bits, &value, sizeof(bits));
  char text[18];
  snprintf(text, sizeof(text), "d%016" PRIx64, bits);
  return text;
}

// Enumerators arrive as their C values. Tests send only values inside each
// enumeration's value range, so the conversion is defined.
JxlColorEncoding ReadColorEncoding(std::istringstream& in) {
  JxlColorEncoding c = {};
  uint32_t value;
  in >> value;
  c.color_space = static_cast<JxlColorSpace>(value);
  in >> value;
  c.white_point = static_cast<JxlWhitePoint>(value);
  for (double& xy : c.white_point_xy) xy = Double(in);
  in >> value;
  c.primaries = static_cast<JxlPrimaries>(value);
  for (double& xy : c.primaries_red_xy) xy = Double(in);
  for (double& xy : c.primaries_green_xy) xy = Double(in);
  for (double& xy : c.primaries_blue_xy) xy = Double(in);
  in >> value;
  c.transfer_function = static_cast<JxlTransferFunction>(value);
  c.gamma = Double(in);
  in >> value;
  c.rendering_intent = static_cast<JxlRenderingIntent>(value);
  return c;
}

// The color encoding that a bundle holds before a read. A read that leaves
// every field of it prints `color=unassigned` instead of the fields.
JxlColorEncoding UnassignedColorEncoding() {
  JxlColorEncoding c = {};
  c.color_space = JXL_COLOR_SPACE_XYB;
  c.white_point = JXL_WHITE_POINT_E;
  c.white_point_xy[0] = -1.5;
  c.white_point_xy[1] = 2.5;
  c.primaries = JXL_PRIMARIES_2100;
  c.primaries_red_xy[0] = 3.5;
  c.primaries_red_xy[1] = 4.5;
  c.primaries_green_xy[0] = 5.5;
  c.primaries_green_xy[1] = 6.5;
  c.primaries_blue_xy[0] = 7.5;
  c.primaries_blue_xy[1] = 8.5;
  c.transfer_function = JXL_TRANSFER_FUNCTION_DCI;
  c.gamma = 0.25;
  c.rendering_intent = JXL_RENDERING_INTENT_SATURATION;
  return c;
}

std::string ColorEncodingTokens(const JxlColorEncoding& c) {
  std::ostringstream out;
  out << "cs=" << static_cast<uint32_t>(c.color_space)
      << " wp=" << static_cast<uint32_t>(c.white_point)
      << " wxy=" << Double(c.white_point_xy[0]) << ','
      << Double(c.white_point_xy[1])
      << " pr=" << static_cast<uint32_t>(c.primaries)
      << " rxy=" << Double(c.primaries_red_xy[0]) << ','
      << Double(c.primaries_red_xy[1])
      << " gxy=" << Double(c.primaries_green_xy[0]) << ','
      << Double(c.primaries_green_xy[1])
      << " bxy=" << Double(c.primaries_blue_xy[0]) << ','
      << Double(c.primaries_blue_xy[1])
      << " tf=" << static_cast<uint32_t>(c.transfer_function)
      << " gamma=" << Double(c.gamma)
      << " ri=" << static_cast<uint32_t>(c.rendering_intent);
  return out.str();
}

void PrintColorEncoding(const JxlColorEncoding& c) {
  std::string tokens = ColorEncodingTokens(c);
  if (tokens == ColorEncodingTokens(UnassignedColorEncoding())) {
    std::cout << " color=unassigned";
  } else {
    std::cout << ' ' << tokens;
  }
}

// A part of the bundle: its bytes as hex, or `z` and a size for that many
// zero bytes, whose pages are never written. The address of an empty part
// stays non-null: the original passes it to memcpy with a zero size, which
// instrumented builds report for a null pointer.
class Part {
 public:
  explicit Part(std::istringstream& in) {
    std::string token;
    in >> token;
    if (!token.empty() && token[0] == 'z') {
      size_ = std::stoull(token.substr(1), nullptr, 10);
      data_ = static_cast<uint8_t*>(calloc(size_ + 1, 1));
    } else {
      std::vector<uint8_t> bytes = Unhex(token);
      size_ = bytes.size();
      data_ = static_cast<uint8_t*>(malloc(size_ + 1));
      if (data_ != nullptr && size_ != 0) memcpy(data_, bytes.data(), size_);
    }
    if (data_ == nullptr) throw std::runtime_error("gain map part allocation");
  }
  Part(const Part&) = delete;
  Part& operator=(const Part&) = delete;
  ~Part() { free(data_); }
  const uint8_t* data() const { return data_; }
  size_t size() const { return size_; }

 private:
  uint8_t* data_ = nullptr;
  size_t size_ = 0;
};

// gm-write: JxlGainMapGetBundleSize, then JxlGainMapWriteBundle into a
// buffer of the requested size.
void Write(std::istringstream& in) {
  int null_bundle;
  int null_size;
  int null_written;
  size_t buffer_size;
  unsigned version;
  in >> null_bundle >> null_size >> null_written >> buffer_size >> version;
  Part metadata(in);
  int has_color_encoding;
  in >> has_color_encoding;
  JxlGainMapBundle bundle;
  bundle.color_encoding = ReadColorEncoding(in);
  Part icc(in);
  Part gain_map(in);
  if (in.fail() || metadata.size() > 0xffff || icc.size() > 0xffffffff ||
      gain_map.size() > 0xffffffff) {
    throw std::runtime_error("gain map write request");
  }
  bundle.jhgm_version = static_cast<uint8_t>(version);
  bundle.gain_map_metadata_size = static_cast<uint16_t>(metadata.size());
  bundle.gain_map_metadata = metadata.data();
  bundle.has_color_encoding = has_color_encoding;
  bundle.alt_icc_size = static_cast<uint32_t>(icc.size());
  bundle.alt_icc = icc.data();
  bundle.gain_map_size = static_cast<uint32_t>(gain_map.size());
  bundle.gain_map = gain_map.data();
  const JxlGainMapBundle* map_bundle = null_bundle ? nullptr : &bundle;

  size_t bundle_size = kUnassigned;
  int size_status = JxlGainMapGetBundleSize(
      map_bundle, null_size ? nullptr : &bundle_size);
  std::vector<uint8_t> buffer(buffer_size, kUnwritten);
  size_t bytes_written = kUnassigned;
  int write_status =
      JxlGainMapWriteBundle(map_bundle, buffer.data(), buffer.size(),
                            null_written ? nullptr : &bytes_written);
  std::cout << "size_ok=" << size_status << " size=" << bundle_size
            << " write_ok=" << write_status << " written=" << bytes_written
            << " buffer=" << Hex(jxl::Bytes(buffer.data(), buffer.size()));
}

std::string Offset(const uint8_t* pointer, const uint8_t* base) {
  if (pointer == nullptr) return "null";
  return std::to_string(pointer - base);
}

// The bundle before a read: distinct values that the original must replace.
JxlGainMapBundle UnassignedBundle() {
  JxlGainMapBundle bundle;
  bundle.jhgm_version = 0xee;
  bundle.gain_map_metadata_size = 0xeeee;
  bundle.gain_map_metadata = nullptr;
  bundle.has_color_encoding = -7;
  bundle.color_encoding = UnassignedColorEncoding();
  bundle.alt_icc_size = 0xeeeeeeee;
  bundle.alt_icc = nullptr;
  bundle.gain_map_size = 0xeeeeeeee;
  bundle.gain_map = nullptr;
  return bundle;
}

void ReadAndPrint(bool null_bundle, bool null_read, const uint8_t* input,
                  size_t size, const uint8_t* base) {
  JxlGainMapBundle bundle = UnassignedBundle();
  size_t bytes_read = kUnassigned;
  int status =
      JxlGainMapReadBundle(null_bundle ? nullptr : &bundle, input, size,
                           null_read ? nullptr : &bytes_read);
  std::cout << "ok=" << status << " read=" << bytes_read
            << " version=" << static_cast<unsigned>(bundle.jhgm_version)
            << " meta=" << bundle.gain_map_metadata_size << '@'
            << Offset(bundle.gain_map_metadata, base)
            << " ce=" << bundle.has_color_encoding;
  PrintColorEncoding(bundle.color_encoding);
  std::cout << " icc=" << bundle.alt_icc_size << '@'
            << Offset(bundle.alt_icc, base)
            << " gm=" << bundle.gain_map_size << '@'
            << Offset(bundle.gain_map, base);
}

// gm-read: JxlGainMapReadBundle on the given bytes. `size` is "=" for the
// whole buffer or a smaller size to pass instead.
void Read(std::istringstream& in) {
  int null_bundle;
  int null_input;
  int null_read;
  std::string size_token;
  std::string hex;
  in >> null_bundle >> null_input >> null_read >> size_token >> hex;
  if (in.fail()) throw std::runtime_error("gain map read request");
  std::vector<uint8_t> buffer = Unhex(hex);
  size_t size = size_token == "=" ? buffer.size()
                                  : std::stoull(size_token, nullptr, 10);
  if (!null_input && size > buffer.size()) {
    throw std::runtime_error("gain map read past the buffer");
  }
  // Keep the address non-null for an empty buffer, so that only the size
  // check of the original can reject it.
  buffer.resize(buffer.size() + 1);
  ReadAndPrint(null_bundle != 0, null_read != 0,
               null_input ? nullptr : buffer.data(), size, buffer.data());
}

// gm-read-huge: a zero buffer of 2^32 + extra bytes, for the check that the
// rest of the buffer fits the 32-bit gain_map_size. The pages are never
// written, so they need no memory.
void ReadHuge(std::istringstream& in) {
  size_t extra;
  in >> extra;
  if (in.fail() || sizeof(size_t) < 8) {
    throw std::runtime_error("gain map huge read request");
  }
  size_t size = (static_cast<size_t>(1) << 32) + extra;
  uint8_t* buffer = static_cast<uint8_t*>(calloc(size, 1));
  if (buffer == nullptr) throw std::runtime_error("gain map huge allocation");
  ReadAndPrint(false, false, buffer, size, buffer);
  free(buffer);
}

// gm-icc: the original WriteICC and zero padding of the given profile, as
// upstream's test helper GetCompressedIccTestProfile calls them.
void CompressIcc(std::istringstream& in, JxlMemoryManager* memory_manager) {
  std::string hex;
  in >> hex;
  if (in.fail()) throw std::runtime_error("gain map ICC request");
  std::vector<uint8_t> icc = Unhex(hex);
  jxl::BitWriter writer(memory_manager);
  jxl::Status status = jxl::WriteICC(jxl::Span<const uint8_t>(icc), &writer,
                                     jxl::LayerType::Header, nullptr);
  std::cout << "ok=" << (status ? 1 : 0);
  if (!status) return;
  writer.ZeroPadToByte();
  std::cout << " compressed=" << Hex(writer.GetSpan());
}

// gm-layout: the C layout of the pinned header's struct.
void Layout() {
  std::cout << "size=" << sizeof(JxlGainMapBundle)
            << " align=" << alignof(JxlGainMapBundle)
            << " jhgm_version=" << offsetof(JxlGainMapBundle, jhgm_version)
            << " gain_map_metadata_size="
            << offsetof(JxlGainMapBundle, gain_map_metadata_size)
            << " gain_map_metadata="
            << offsetof(JxlGainMapBundle, gain_map_metadata)
            << " has_color_encoding="
            << offsetof(JxlGainMapBundle, has_color_encoding)
            << " color_encoding=" << offsetof(JxlGainMapBundle, color_encoding)
            << " alt_icc_size=" << offsetof(JxlGainMapBundle, alt_icc_size)
            << " alt_icc=" << offsetof(JxlGainMapBundle, alt_icc)
            << " gain_map_size=" << offsetof(JxlGainMapBundle, gain_map_size)
            << " gain_map=" << offsetof(JxlGainMapBundle, gain_map);
}

}  // namespace

bool GainMapCommand(const std::string& command, std::istringstream& in,
                    JxlMemoryManager* memory_manager) {
  if (command.rfind("gm-", 0) != 0) return false;
  if (command == "gm-write") {
    Write(in);
  } else if (command == "gm-read") {
    Read(in);
  } else if (command == "gm-read-huge") {
    ReadHuge(in);
  } else if (command == "gm-icc") {
    CompressIcc(in, memory_manager);
  } else if (command == "gm-layout") {
    Layout();
  } else {
    throw std::runtime_error("unknown gain map command");
  }
  return true;
}
