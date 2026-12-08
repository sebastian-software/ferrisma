#!/usr/bin/env python3
"""Embed an arbitrary ICC profile into a bare JPEG XL codestream (ISO/IEC 18181-1).

Standard library only. Parses ImageHeader (SizeHeader + ImageMetadata), rewrites
`colour_encoding` to `want_icc = true` (`ColorSpace::RGB`), appends a valid JXL
ICC stream encoded with a flat 8-bit prefix code (uncompressed literal command
stream after the standard 128-byte header prediction), pads to a byte boundary,
and copies the byte-aligned frame data unchanged.

Usage:
    python3 -I tests/fixtures/jxl-color/tools/embed_icc.py <in.jxl> <profile.icc> <out.jxl>
"""

import struct
import sys


class Reader:
    def __init__(self, data: bytes):
        self.data = data
        self.pos = 0

    def bits(self, n: int) -> int:
        value = 0
        for i in range(n):
            byte = self.data[(self.pos + i) // 8]
            value |= ((byte >> ((self.pos + i) % 8)) & 1) << i
        self.pos += n
        return value

    def bool(self) -> bool:
        return self.bits(1) == 1

    def u32(self, dists) -> int:
        kind, a, b = dists[self.bits(2)]
        return a if kind == "val" else a + self.bits(b)

    def enum(self) -> int:
        return self.u32(ENUM)


class Writer:
    def __init__(self):
        self.out = []

    def bits(self, n: int, value: int):
        for i in range(n):
            self.out.append((value >> i) & 1)

    def u64(self, value: int):
        """ISO/IEC 18181-1 U64 coder (`u64_coder::read`)."""
        if value == 0:
            self.bits(2, 0)
        elif 1 <= value <= 16:
            self.bits(2, 1)
            self.bits(4, value - 1)
        elif 17 <= value <= 272:
            self.bits(2, 2)
            self.bits(8, value - 17)
        else:
            self.bits(2, 3)
            self.bits(12, value & 0xFFF)
            rem = value >> 12
            shift = 12
            while rem > 0:
                self.bits(1, 1)
                if shift == 60:
                    self.bits(4, rem & 0xF)
                    return
                self.bits(8, rem & 0xFF)
                rem >>= 8
                shift += 8
            self.bits(1, 0)

    def varlen_u16(self, value: int):
        """`decode_var_len_uint16` inverse."""
        if value == 0:
            self.bits(1, 0)
        elif value == 1:
            self.bits(1, 1)
            self.bits(4, 0)
        else:
            nbits = value.bit_length() - 1
            self.bits(1, 1)
            self.bits(4, nbits)
            self.bits(nbits, value - (1 << nbits))

    def to_bytes(self) -> bytes:
        bits = list(self.out)
        while len(bits) % 8:
            bits.append(0)
        out = bytearray()
        for i in range(0, len(bits), 8):
            out.append(sum(bit << j for j, bit in enumerate(bits[i : i + 8])))
        return bytes(out)


ENUM = [("val", 0, 0), ("val", 1, 0), ("bits", 2, 4), ("bits", 18, 6)]
SIZE = [("bits", 1, 9), ("bits", 1, 13), ("bits", 1, 18), ("bits", 1, 30)]
CUSTOMXY = [(0, 19), (524288, 19), (1048576, 20), (2097152, 21)]


def skip_size_header(r: Reader):
    div8 = r.bool()
    if div8:
        r.bits(5)
    else:
        r.u32(SIZE)
    ratio = r.bits(3)
    if ratio == 0:
        if div8:
            r.bits(5)
        else:
            r.u32(SIZE)


def varint(n: int) -> bytes:
    out = bytearray()
    while True:
        b = n & 0x7F
        n >>= 7
        if n:
            out.append(b | 0x80)
        else:
            out.append(b)
            return bytes(out)


def predict_icc_stream(icc: bytes) -> bytes:
    """Build the pre-entropy ICC byte stream accepted by `unpredict_icc`."""
    assert len(icc) >= 128, "ICC profile must be at least 128 bytes"
    osize = len(icc)
    # Initial 128-byte header prediction from `icc_initial_header_prediction`.
    header = bytearray(128)
    header[0:4] = struct.pack(">I", osize)
    header[8] = 4
    header[12:24] = b"mntrRGB XYZ "
    header[36:40] = b"acsp"
    header[70:80] = bytes([246, 214, 0, 1, 0, 0, 0, 0, 211, 45])

    data = bytearray()
    for i in range(128):
        if i == 8:
            header[80:84] = icc[4:8]
        if i == 41:
            if icc[40] == ord("A"):
                header[41:44] = b"PPL"
            if icc[40] == ord("M"):
                header[41:44] = b"SFT"
        if i == 42:
            if icc[40:42] == b"SG":
                header[42:44] = b"I "
            if icc[40:42] == b"SU":
                header[42:44] = b"NW"
        data.append((icc[i] - header[i]) & 0xFF)

    # Command stream: numtags = 0 (skip tag-table synthesis), then
    # COMMAND_INSERT (1) for the remaining bytes verbatim.
    rest_len = osize - 128
    cmds = bytearray([0])
    if rest_len > 0:
        cmds.append(1)  # COMMAND_INSERT
        cmds.extend(varint(rest_len))
        data.extend(icc[128:])

    return varint(osize) + varint(len(cmds)) + bytes(cmds) + bytes(data)


def bit_reverse_8(b: int) -> int:
    r = 0
    for i in range(8):
        if b & (1 << i):
            r |= 1 << (7 - i)
    return r


def write_icc_entropy_stream(w: Writer, icc: bytes):
    """Write `ICCReader::init` + `ICCReader::process` bitstream."""
    enc = predict_icc_stream(icc)
    w.u64(len(enc))
    # LZ77Params: enabled = false.
    w.bits(1, 0)
    # Context map (41 contexts -> 1 histogram): is_simple=1, bits_per_entry=0.
    w.bits(1, 1)
    w.bits(2, 0)
    # use_prefix_code = 1 -> log_alpha_size = 15 (PREFIX_MAX_BITS).
    w.bits(1, 1)
    # HybridUintConfig for 1 histogram: split_exponent = 8 (4 bits for log_alpha_size=15),
    # msb_in_token = 0 (4 bits for split_exponent=8), lsb_in_token = 0 (4 bits).
    # Tokens 0..255 decode literally to 0..255 with zero extra bits.
    w.bits(4, 8)
    w.bits(4, 0)
    w.bits(4, 0)
    # Prefix alphabet size = 256 -> varlen_u16(255).
    w.varlen_u16(255)
    # HuffmanDecodingData::read_from_bit_stream(256):
    # simple_code_or_skip = 0 (2 bits).
    # CODE_LENGTH_CODE_ORDER = [1, 2, 3, 4, 0, 5, 17, 6, 16, 7, 8, 9, 10, 11, 12, 13, 14, 15].
    # Give symbol 8 code length 1 (HUFF code 0b0111, 4 bits) and all other 17 entries 0 (0b00, 2 bits).
    # That produces num_codes == 1, so every symbol 0..=255 gets length 8 with 0 extra bits!
    w.bits(2, 0)
    order = [1, 2, 3, 4, 0, 5, 17, 6, 16, 7, 8, 9, 10, 11, 12, 13, 14, 15]
    for idx in order:
        if idx == 8:
            w.bits(4, 0b0111)  # value = 1
        else:
            w.bits(2, 0b00)  # value = 0
    # Canonical 8-bit prefix code: symbol b has bit-reversed 8-bit code.
    for byte in enc:
        w.bits(8, bit_reverse_8(byte))


def embed_icc_in_jxl(jxl_bytes: bytes, icc_bytes: bytes) -> bytes:
    """Replace the color encoding of a bare JXL codestream with `icc_bytes`."""
    assert jxl_bytes[:2] == b"\xff\x0a", "bare JPEG XL codestream required"
    r = Reader(jxl_bytes)
    r.pos = 16
    skip_size_header(r)
    meta_start = r.pos

    all_default = r.bool()
    if all_default:
        # ImageMetadata was all_default (8-bit RGB, XYB=true, sRGB, no extra_fields,
        # default_m=true). Expand it to explicit non-default metadata with want_icc=true.
        header_end = r.pos
        w = Writer()
        # Copy signature + SizeHeader verbatim.
        for i in range(meta_start):
            w.bits(1, (jxl_bytes[i // 8] >> (i % 8)) & 1)
        w.bits(1, 0)  # ImageMetadata.all_default = false
        w.bits(1, 0)  # extra_fields = false
        w.bits(1, 0)  # float_sample = false
        w.bits(2, 0)  # bits_per_sample = 8
        w.bits(1, 1)  # modular_16bit_buffers = true (default)
        w.bits(2, 0)  # num_extra_channels = 0
        w.bits(1, 1)  # xyb_encoded = true (default)
        # ColourEncoding: all_default = 0, want_icc = 1, colour_space = RGB (0)
        w.bits(1, 0)
        w.bits(1, 1)
        w.bits(2, 0)
        w.bits(2, 0)  # extensions = 0
        w.bits(1, 1)  # default_m = true
        write_icc_entropy_stream(w, icc_bytes)
        aligned = (header_end + 7) // 8
        return w.to_bytes() + jxl_bytes[aligned:]

    extra_fields = r.bool()
    if extra_fields:
        r.bits(3)  # orientation - 1
        assert not r.bool(), "intrinsic size unsupported"
        assert not r.bool(), "preview unsupported"
        assert not r.bool(), "animation unsupported"
    # BitDepth
    if r.bool():  # float_sample
        r.u32([("val", 32, 0), ("val", 16, 0), ("val", 24, 0), ("bits", 1, 6)])
        r.bits(4)
    else:
        r.u32([("val", 8, 0), ("val", 10, 0), ("val", 12, 0), ("bits", 1, 6)])
    r.bool()  # modular_16bit_buffers
    num_extra = r.u32([("val", 0, 0), ("val", 1, 0), ("bits", 2, 4), ("bits", 1, 12)])
    assert num_extra == 0, "extra channels unsupported"
    r.bool()  # xyb_encoded
    ce_start = r.pos
    if not r.bool():  # colour_encoding.all_default
        assert not r.bool(), "source already has want_icc=true"
        space = r.enum()
        if space != 3:
            if r.enum() == 2:
                r.u32(CUSTOMXY)
                r.u32(CUSTOMXY)
        if space not in (1, 3):
            if r.enum() == 2:
                for _ in range(6):
                    r.u32(CUSTOMXY)
        if r.bool():
            r.bits(24)
        else:
            r.enum()
        r.enum()  # rendering_intent
    ce_end = r.pos
    if extra_fields:
        if not r.bool():  # tone_mapping.all_default
            r.bits(16)
            r.bits(16)
            r.bits(1)
            r.bits(16)
    selector = r.bits(2)
    assert selector == 0, "extensions unsupported"
    assert r.bool(), "custom opsin/upsampling weights unsupported"
    header_end = r.pos

    w = Writer()
    for i in range(ce_start):
        w.bits(1, (jxl_bytes[i // 8] >> (i % 8)) & 1)
    # ColourEncoding: all_default = 0, want_icc = 1, colour_space = RGB (0).
    w.bits(1, 0)
    w.bits(1, 1)
    w.bits(2, 0)
    for i in range(ce_end, header_end):
        w.bits(1, (jxl_bytes[i // 8] >> (i % 8)) & 1)
    write_icc_entropy_stream(w, icc_bytes)
    aligned = (header_end + 7) // 8
    return w.to_bytes() + jxl_bytes[aligned:]


def main():
    if len(sys.argv) != 4:
        sys.exit(f"usage: {sys.argv[0]} <in.jxl> <profile.icc> <out.jxl>")
    src = open(sys.argv[1], "rb").read()
    icc = open(sys.argv[2], "rb").read()
    out = embed_icc_in_jxl(src, icc)
    open(sys.argv[3], "wb").write(out)


if __name__ == "__main__":
    main()
