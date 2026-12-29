//! Pure-Rust helpers for the WP12-WP15 end-to-end conformance tests.
//!
//! Replaces the C-ABI consumer-tool harnesses (`abi/tests/wp*_tools.rs`) with
//! direct calls into `ferrisma-libwebp`:
//! - RFC 1321 MD5 for checking `upstream/libwebp-test-data/libwebp_tests.md5`
//! - Exact serializers matching `imageio/image_enc.c` (`PAM`, `PPM`, `BMP`,
//!   `TIFF`, `PGM`, `RAW_YUV`, `ALPHA`, 16-bit `PGM`)
//! - Exact PNM and WebP loaders matching `imageio/pnmdec.c` and
//!   `imageio/webpdec.c` (including `ICCP`/`EXIF`/`XMP ` metadata extraction
//!   through `webp::demux::demux`)
//! - Process-wide `CPU_QUERY` guard for `-noasm` equivalence checks.

#![allow(
    dead_code,
    reason = "each conformance test crate uses a subset of these helpers"
)]

use std::borrow::Cow;
use std::fmt::Write as _;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use webp::dec::webp_dec::webp_decode;
use webp::demux::demux::{webp_demux_get_chunk, webp_demux_get_i};
use webp::dsp::cpu::{disable_cpu_query, use_builtin_cpu_query};
use webp::enc::picture_csp_enc::{webp_picture_import_rgb, webp_picture_import_rgba};
use webp::enc::picture_enc::{webp_picture_alloc, webp_picture_free};
use webp::webp::decode::{
    WEBP_CSP_MODE, WebPDecBuffer, WebPDecBufferPlanes, WebPDecoderConfig, webp_get_features,
    webp_init_decoder_config, webp_is_alpha_mode, webp_is_premultiplied_mode,
};
use webp::webp::demux::{WebPFormatFeature, webp_demux};
use webp::webp::encode::{WEBP_MAX_DIMENSION, WebPEncCSP, WebPPicture};
use webp::webp::mux_types::{WebPData, WebPFeatureFlags};

/// Serializes process-wide CPU-query toggles (`disable_cpu_query` /
/// `use_builtin_cpu_query`) across tests running in the same binary.
static CPU_QUERY_LOCK: Mutex<()> = Mutex::new(());

/// Holds the CPU-query lock and restores the built-in query on drop.
pub struct CpuQueryGuard<'a> {
    _lock: MutexGuard<'a, ()>,
}

impl CpuQueryGuard<'_> {
    /// Locks CPU-query access in the current (built-in) mode.
    pub fn builtin() -> Self {
        let lock = CPU_QUERY_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        use_builtin_cpu_query();
        Self { _lock: lock }
    }

    /// Locks CPU-query access and disables the query (matching C `-noasm`).
    pub fn disabled() -> Self {
        let lock = CPU_QUERY_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        disable_cpu_query();
        Self { _lock: lock }
    }
}

impl Drop for CpuQueryGuard<'_> {
    fn drop(&mut self) {
        use_builtin_cpu_query();
    }
}

//------------------------------------------------------------------------------
// Pure-Rust RFC 1321 MD5

/// Returns the lowercase 32-hex-digit MD5 digest of `data`.
pub fn md5_hex(data: &[u8]) -> String {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5,
        9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10,
        15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76a_a478,
        0xe8c7_b756,
        0x2420_70db,
        0xc1bd_ceee,
        0xf57c_0faf,
        0x4787_c62a,
        0xa830_4613,
        0xfd46_9501,
        0x6980_98d8,
        0x8b44_f7af,
        0xffff_5bb1,
        0x895c_d7be,
        0x6b90_1122,
        0xfd98_7193,
        0xa679_438e,
        0x49b4_0821,
        0xf61e_2562,
        0xc040_b340,
        0x265e_5a51,
        0xe9b6_c7aa,
        0xd62f_105d,
        0x0244_1453,
        0xd8a1_e681,
        0xe7d3_fbc8,
        0x21e1_cde6,
        0xc337_07d6,
        0xf4d5_0d87,
        0x455a_14ed,
        0xa9e3_e905,
        0xfcef_a3f8,
        0x676f_02d9,
        0x8d2a_4c8a,
        0xfffa_3942,
        0x8771_f681,
        0x6d9d_6122,
        0xfde5_380c,
        0xa4be_ea44,
        0x4bde_cfa9,
        0xf6bb_4b60,
        0xbebf_bc70,
        0x289b_7ec6,
        0xeaa1_27fa,
        0xd4ef_3085,
        0x0488_1d05,
        0xd9d4_d039,
        0xe6db_99e5,
        0x1fa2_7cf8,
        0xc4ac_5665,
        0xf429_2244,
        0x432a_ff97,
        0xab94_23a7,
        0xfc93_a039,
        0x655b_59c3,
        0x8f0c_cc92,
        0xffef_f47d,
        0x8584_5dd1,
        0x6fa8_7e4f,
        0xfe2c_e6e0,
        0xa301_4314,
        0x4e08_11a1,
        0xf753_7e82,
        0xbd3a_f235,
        0x2ad7_d2bb,
        0xeb86_d391,
    ];

    let mut a0: u32 = 0x6745_2301;
    let mut b0: u32 = 0xefcd_ab89;
    let mut c0: u32 = 0x98ba_dcfe;
    let mut d0: u32 = 0x1032_5476;

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut process = |block: &[u8; 64]| {
        let mut m = [0u32; 16];
        for (slot, chunk) in m.iter_mut().zip(block.as_chunks::<4>().0) {
            *slot = u32::from_le_bytes(*chunk);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | (!b & d), i),
                16..=31 => ((d & b) | (!d & c), (5 * i + 1) & 15),
                32..=47 => (b ^ c ^ d, (3 * i + 5) & 15),
                _ => (c ^ (b | !d), (7 * i) & 15),
            };
            let temp = d;
            d = c;
            c = b;
            let sum = a.wrapping_add(f).wrapping_add(K[i]).wrapping_add(m[g]);
            b = b.wrapping_add(sum.rotate_left(S[i]));
            a = temp;
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    };

    let (chunks, rem) = data.as_chunks::<64>();
    for chunk in chunks {
        process(chunk);
    }
    let mut tail = [0u8; 128];
    tail[..rem.len()].copy_from_slice(rem);
    tail[rem.len()] = 0x80;
    let total = if rem.len() < 56 { 64 } else { 128 };
    tail[total - 8..total].copy_from_slice(&bit_len.to_le_bytes());
    process(tail[..64].try_into().unwrap());
    if total == 128 {
        process(tail[64..128].try_into().unwrap());
    }

    let mut hex = String::with_capacity(32);
    for word in [a0, b0, c0, d0] {
        for byte in word.to_le_bytes() {
            write!(hex, "{byte:02x}").unwrap();
        }
    }
    hex
}

//------------------------------------------------------------------------------
// Image serializers matching upstream `imageio/image_enc.c`

fn rgba_view<'a>(buffer: &'a WebPDecBuffer<'_>) -> (&'a [u8], usize, usize, usize, usize) {
    let WebPDecBufferPlanes::RGBA(rgba) = buffer.u else {
        panic!("expected RGBA buffer");
    };
    let slice = buffer.storage.region(rgba.rgba.region).unwrap();
    let width = usize::try_from(buffer.width).unwrap();
    let height = usize::try_from(buffer.height).unwrap();
    let stride = usize::try_from(rgba.stride).unwrap();
    (slice, rgba.rgba.offset, stride, width, height)
}

/// `WebPWritePAM`: P7 `RGB_ALPHA` header + 4-byte RGBA rows.
pub fn write_pam(buffer: &WebPDecBuffer<'_>) -> Vec<u8> {
    let (data, offset, stride, width, height) = rgba_view(buffer);
    write_pam_rgba(width, height, data, offset, stride)
}

/// Serializes an RGBA pixel buffer as P7 PAM, matching `WebPWritePAM`.
pub fn write_pam_rgba(
    width: usize,
    height: usize,
    data: &[u8],
    offset: usize,
    stride: usize,
) -> Vec<u8> {
    let mut out = format!(
        "P7\nWIDTH {width}\nHEIGHT {height}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n"
    )
    .into_bytes();
    for y in 0..height {
        let start = offset + y * stride;
        out.extend_from_slice(&data[start..start + width * 4]);
    }
    out
}

/// Serializes an RGBA pixel buffer as uncompressed TIFF, matching `WebPWriteTIFF`.
pub fn write_tiff_rgba(width: usize, height: usize, rgba: &[u8]) -> Vec<u8> {
    let stride = width * 4;
    let buf = WebPDecBuffer {
        colorspace: WEBP_CSP_MODE::MODE_RGBA,
        width: width as i32,
        height: height as i32,
        u: WebPDecBufferPlanes::RGBA(webp::webp::decode::WebPRGBABuffer {
            rgba: webp::webp::types::PlaneOffset {
                region: 0,
                offset: 0,
            },
            stride: stride as i32,
            size: rgba.len(),
        }),
        storage: webp::webp::types::PlaneStorage::Shared(vec![rgba]),
        ..WebPDecBuffer::default()
    };
    write_tiff(&buf)
}

/// `WebPWritePPM`: P6 header + 3-byte RGB rows.
pub fn write_ppm(buffer: &WebPDecBuffer<'_>) -> Vec<u8> {
    let (data, offset, stride, width, height) = rgba_view(buffer);
    let mut out = format!("P6\n{width} {height}\n255\n").into_bytes();
    for y in 0..height {
        let start = offset + y * stride;
        out.extend_from_slice(&data[start..start + width * 3]);
    }
    out
}

/// `WebPWrite16bAsPGM`: P5 header + 2-byte rows.
pub fn write_16b_as_pgm(buffer: &WebPDecBuffer<'_>) -> Vec<u8> {
    let (data, offset, stride, width, height) = rgba_view(buffer);
    let mut out = format!("P5\n{} {height}\n255\n", width * 2).into_bytes();
    for y in 0..height {
        let start = offset + y * stride;
        out.extend_from_slice(&data[start..start + width * 2]);
    }
    out
}

fn put_le16(dst: &mut [u8], value: u32) {
    dst[0] = (value & 0xff) as u8;
    dst[1] = ((value >> 8) & 0xff) as u8;
}

fn put_le32(dst: &mut [u8], value: u32) {
    put_le16(dst, value & 0xffff);
    put_le16(&mut dst[2..], value >> 16);
}

/// `WebPWriteBMP`: BITMAPINFOHEADER / BITMAPV3INFOHEADER + bottom-up rows.
pub fn write_bmp(buffer: &WebPDecBuffer<'_>) -> Vec<u8> {
    let (data, offset, stride, width, height) = rgba_view(buffer);
    let has_alpha = webp_is_alpha_mode(buffer.colorspace);
    let header_size = 54 + if has_alpha { 16 } else { 0 };
    let bytes_per_px = if has_alpha { 4 } else { 3 };
    let line_size = bytes_per_px * width;
    let bmp_stride = (line_size + 3) & !3;
    let image_size = bmp_stride * height;
    let total_size = image_size + header_size;

    let mut header = [0u8; 70];
    put_le16(&mut header[0..], 0x4d42);
    put_le32(&mut header[2..], total_size as u32);
    put_le32(&mut header[10..], header_size as u32);
    put_le32(&mut header[14..], (header_size - 14) as u32);
    put_le32(&mut header[18..], width as u32);
    put_le32(&mut header[22..], height as u32);
    put_le16(&mut header[26..], 1);
    put_le16(&mut header[28..], (bytes_per_px * 8) as u16 as u32);
    put_le32(&mut header[30..], if has_alpha { 3 } else { 0 });
    put_le32(&mut header[34..], image_size as u32);
    put_le32(&mut header[38..], 2400);
    put_le32(&mut header[42..], 2400);
    if has_alpha {
        put_le32(&mut header[54..], 0x00ff_0000);
        put_le32(&mut header[58..], 0x0000_ff00);
        put_le32(&mut header[62..], 0x0000_00ff);
        put_le32(&mut header[66..], 0xff00_0000);
    }

    let mut out = Vec::with_capacity(total_size);
    out.extend_from_slice(&header[..header_size]);
    let pad = bmp_stride - line_size;
    for y in 0..height {
        let start = offset + (height - 1 - y) * stride;
        out.extend_from_slice(&data[start..start + line_size]);
        out.resize(out.len() + pad, 0);
    }
    out
}

/// `WebPWriteTIFF`: uncompressed little-endian TIFF matching `image_enc.c`.
pub fn write_tiff(buffer: &WebPDecBuffer<'_>) -> Vec<u8> {
    const NUM_IFD_ENTRIES: usize = 15;
    const EXTRA_DATA_SIZE: usize = 16;
    const EXTRA_DATA_OFFSET: usize = 10 + 12 * NUM_IFD_ENTRIES + 4;
    const TIFF_HEADER_SIZE: usize = EXTRA_DATA_OFFSET + EXTRA_DATA_SIZE;

    let (data, offset, stride, width, height) = rgba_view(buffer);
    let has_alpha = webp_is_alpha_mode(buffer.colorspace);
    let bytes_per_px: u8 = if has_alpha { 4 } else { 3 };
    let extra = EXTRA_DATA_OFFSET as u8;
    let hdr_sz = TIFF_HEADER_SIZE as u8;

    let mut header: [u8; TIFF_HEADER_SIZE] = [
        0x49,
        0x49,
        0x2a,
        0x00,
        8,
        0,
        0,
        0,
        0,
        0,
        // IFD entries
        0x00,
        0x01,
        3,
        0,
        1,
        0,
        0,
        0,
        0,
        0,
        0,
        0, // 10: Width
        0x01,
        0x01,
        3,
        0,
        1,
        0,
        0,
        0,
        0,
        0,
        0,
        0, // 22: Height
        0x02,
        0x01,
        3,
        0,
        0,
        0,
        0,
        0,
        extra,
        0,
        0,
        0, // 34: BitsPerSample
        0x03,
        0x01,
        3,
        0,
        1,
        0,
        0,
        0,
        1,
        0,
        0,
        0, // 46: Compression
        0x06,
        0x01,
        3,
        0,
        1,
        0,
        0,
        0,
        2,
        0,
        0,
        0, // 58: Photometric
        0x11,
        0x01,
        4,
        0,
        1,
        0,
        0,
        0,
        hdr_sz,
        0,
        0,
        0, // 70: StripOffsets
        0x12,
        0x01,
        3,
        0,
        1,
        0,
        0,
        0,
        1,
        0,
        0,
        0, // 82: Orientation
        0x15,
        0x01,
        3,
        0,
        1,
        0,
        0,
        0,
        0,
        0,
        0,
        0, // 94: SamplesPerPixel
        0x16,
        0x01,
        3,
        0,
        1,
        0,
        0,
        0,
        0,
        0,
        0,
        0, // 106: RowsPerStrip
        0x17,
        0x01,
        4,
        0,
        1,
        0,
        0,
        0,
        0,
        0,
        0,
        0, // 118: StripByteCount
        0x1a,
        0x01,
        5,
        0,
        1,
        0,
        0,
        0,
        extra + 8,
        0,
        0,
        0, // 130: XResolution
        0x1b,
        0x01,
        5,
        0,
        1,
        0,
        0,
        0,
        extra + 8,
        0,
        0,
        0, // 142: YResolution
        0x1c,
        0x01,
        3,
        0,
        1,
        0,
        0,
        0,
        1,
        0,
        0,
        0, // 154: PlanarConfiguration
        0x28,
        0x01,
        3,
        0,
        1,
        0,
        0,
        0,
        2,
        0,
        0,
        0, // 166: ResolutionUnit
        0x52,
        0x01,
        3,
        0,
        1,
        0,
        0,
        0,
        0,
        0,
        0,
        0, // 178: ExtraSamples
        0,
        0,
        0,
        0, // 190: IFD terminator
        // EXTRA_DATA_OFFSET:
        8,
        0,
        8,
        0,
        8,
        0,
        8,
        0, // BitsPerSample
        72,
        0,
        0,
        0,
        1,
        0,
        0,
        0, // 72 pixels/inch
    ];
    header[38] = bytes_per_px;
    header[102] = bytes_per_px;
    header[8] = if has_alpha {
        NUM_IFD_ENTRIES as u8
    } else {
        (NUM_IFD_ENTRIES - 1) as u8
    };
    header[186] = if webp_is_premultiplied_mode(buffer.colorspace) {
        1
    } else {
        2
    };
    put_le32(&mut header[10 + 8..], width as u32);
    put_le32(&mut header[22 + 8..], height as u32);
    put_le32(&mut header[106 + 8..], height as u32);
    put_le32(
        &mut header[118 + 8..],
        (width * usize::from(bytes_per_px) * height) as u32,
    );
    if !has_alpha {
        put_le32(&mut header[178..], 0);
    }

    let row_len = width * usize::from(bytes_per_px);
    let mut out = Vec::with_capacity(TIFF_HEADER_SIZE + row_len * height);
    out.extend_from_slice(&header);
    for y in 0..height {
        let start = offset + y * stride;
        out.extend_from_slice(&data[start..start + row_len]);
    }
    out
}

/// `WebPWritePGM`: P5 IMC4 planar YUV(A) layout matching `image_enc.c`.
pub fn write_pgm(buffer: &WebPDecBuffer<'_>) -> Vec<u8> {
    let WebPDecBufferPlanes::YUVA(yuv) = buffer.u else {
        panic!("expected YUVA buffer");
    };
    let y_data = buffer.storage.region(yuv.y.region).unwrap();
    let u_data = buffer.storage.region(yuv.u.region).unwrap();
    let v_data = buffer.storage.region(yuv.v.region).unwrap();
    let width = usize::try_from(buffer.width).unwrap();
    let height = usize::try_from(buffer.height).unwrap();
    let uv_width = width.div_ceil(2);
    let uv_height = height.div_ceil(2);
    let a_height = if yuv.a.is_some() { height } else { 0 };
    let y_stride = usize::try_from(yuv.y_stride).unwrap();
    let u_stride = usize::try_from(yuv.u_stride).unwrap();
    let v_stride = usize::try_from(yuv.v_stride).unwrap();

    let mut out = format!(
        "P5\n{} {}\n255\n",
        (width + 1) & !1,
        height + uv_height + a_height
    )
    .into_bytes();
    for y in 0..height {
        let start = yuv.y.offset + y * y_stride;
        out.extend_from_slice(&y_data[start..start + width]);
        if width & 1 != 0 {
            out.push(0);
        }
    }
    for y in 0..uv_height {
        let u_start = yuv.u.offset + y * u_stride;
        let v_start = yuv.v.offset + y * v_stride;
        out.extend_from_slice(&u_data[u_start..u_start + uv_width]);
        out.extend_from_slice(&v_data[v_start..v_start + uv_width]);
    }
    if let Some(a_off) = yuv.a {
        let a_data = buffer.storage.region(a_off.region).unwrap();
        let a_stride = usize::try_from(yuv.a_stride).unwrap();
        for y in 0..a_height {
            let start = a_off.offset + y * a_stride;
            out.extend_from_slice(&a_data[start..start + width]);
            if width & 1 != 0 {
                out.push(0);
            }
        }
    }
    out
}

/// `WebPWriteYUV`: raw planar Y, U, V (and A if present) matching `image_enc.c`.
pub fn write_yuv(buffer: &WebPDecBuffer<'_>) -> Vec<u8> {
    let WebPDecBufferPlanes::YUVA(yuv) = buffer.u else {
        panic!("expected YUVA buffer");
    };
    let y_data = buffer.storage.region(yuv.y.region).unwrap();
    let u_data = buffer.storage.region(yuv.u.region).unwrap();
    let v_data = buffer.storage.region(yuv.v.region).unwrap();
    let width = usize::try_from(buffer.width).unwrap();
    let height = usize::try_from(buffer.height).unwrap();
    let uv_width = width.div_ceil(2);
    let uv_height = height.div_ceil(2);
    let y_stride = usize::try_from(yuv.y_stride).unwrap();
    let u_stride = usize::try_from(yuv.u_stride).unwrap();
    let v_stride = usize::try_from(yuv.v_stride).unwrap();

    let mut out = Vec::new();
    for y in 0..height {
        let start = yuv.y.offset + y * y_stride;
        out.extend_from_slice(&y_data[start..start + width]);
    }
    for y in 0..uv_height {
        let start = yuv.u.offset + y * u_stride;
        out.extend_from_slice(&u_data[start..start + uv_width]);
    }
    for y in 0..uv_height {
        let start = yuv.v.offset + y * v_stride;
        out.extend_from_slice(&v_data[start..start + uv_width]);
    }
    if let Some(a_off) = yuv.a {
        let a_data = buffer.storage.region(a_off.region).unwrap();
        let a_stride = usize::try_from(yuv.a_stride).unwrap();
        for y in 0..height {
            let start = a_off.offset + y * a_stride;
            out.extend_from_slice(&a_data[start..start + width]);
        }
    }
    out
}

/// `WebPWriteAlphaPlane`: P5 header + alpha plane matching `image_enc.c`.
pub fn write_alpha_plane(buffer: &WebPDecBuffer<'_>) -> Vec<u8> {
    let WebPDecBufferPlanes::YUVA(yuv) = buffer.u else {
        panic!("expected YUVA buffer");
    };
    let a_off = yuv.a.expect("alpha plane present");
    let data = buffer.storage.region(a_off.region).unwrap();
    let width = usize::try_from(buffer.width).unwrap();
    let height = usize::try_from(buffer.height).unwrap();
    let a_stride = usize::try_from(yuv.a_stride).unwrap();
    let mut out = format!("P5\n{width} {height}\n255\n").into_bytes();
    for y in 0..height {
        let start = a_off.offset + y * a_stride;
        out.extend_from_slice(&data[start..start + width]);
    }
    out
}

//------------------------------------------------------------------------------
// Image loaders matching upstream `imageio/pnmdec.c` and `imageio/webpdec.c`

/// Metadata extracted from a WebP container (`ICCP`, `EXIF`, `XMP `).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WebpMetadata {
    pub iccp: Option<Vec<u8>>,
    pub exif: Option<Vec<u8>>,
    pub xmp: Option<Vec<u8>>,
}

/// Parses P5 (PGM), P6 (PPM), or P7 (PAM) into `pic`, matching `ReadPNM`.
pub fn read_pnm(data: &[u8], pic: &mut WebPPicture<'_>, keep_alpha: bool) -> bool {
    fn read_line(data: &[u8], mut off: usize) -> Option<(String, usize)> {
        loop {
            if off >= data.len() {
                return None;
            }
            let start = off;
            while off < data.len() && data[off] != b'\n' {
                off += 1;
            }
            let line_bytes = &data[start..off];
            if off < data.len() && data[off] == b'\n' {
                off += 1;
            }
            if line_bytes.is_empty() || line_bytes[0] == b'#' {
                continue;
            }
            let line = String::from_utf8_lossy(line_bytes).into_owned();
            return Some((line, off));
        }
    }

    let Some((magic, mut off)) = read_line(data, 0) else {
        return false;
    };
    let Some(kind) = magic
        .strip_prefix('P')
        .and_then(|s| s.trim().parse::<i32>().ok())
    else {
        return false;
    };
    if !(5..=7).contains(&kind) {
        return false;
    }

    let (width, height, depth, max_value): (i32, i32, i32, i32);
    if kind == 7 {
        let (mut w, mut h, mut d, mut mv) = (None, None, None, None);
        loop {
            let Some((line, next)) = read_line(data, off) else {
                return false;
            };
            off = next;
            let trimmed = line.trim();
            if trimmed == "ENDHDR" {
                break;
            } else if let Some(v) = trimmed.strip_prefix("WIDTH ") {
                w = v.trim().parse::<i32>().ok();
            } else if let Some(v) = trimmed.strip_prefix("HEIGHT ") {
                h = v.trim().parse::<i32>().ok();
            } else if let Some(v) = trimmed.strip_prefix("DEPTH ") {
                d = v.trim().parse::<i32>().ok();
            } else if let Some(v) = trimmed.strip_prefix("MAXVAL ") {
                mv = v.trim().parse::<i32>().ok();
            } else if matches!(
                trimmed,
                "TUPLTYPE RGB_ALPHA"
                    | "TUPLTYPE RGB"
                    | "TUPLTYPE GRAYSCALE_ALPHA"
                    | "TUPLTYPE GRAYSCALE"
            ) {
                continue;
            } else {
                return false;
            }
        }
        let (Some(w), Some(h), Some(d), Some(mv)) = (w, h, d, mv) else {
            return false;
        };
        (width, height, depth, max_value) = (w, h, d, mv);
    } else {
        let Some((dims, next)) = read_line(data, off) else {
            return false;
        };
        off = next;
        let mut parts = dims.split_whitespace();
        let (Some(w), Some(h)) = (
            parts.next().and_then(|s| s.parse::<i32>().ok()),
            parts.next().and_then(|s| s.parse::<i32>().ok()),
        ) else {
            return false;
        };
        let Some((mv_line, next)) = read_line(data, off) else {
            return false;
        };
        off = next;
        let Some(mv) = mv_line.trim().parse::<i32>().ok() else {
            return false;
        };
        (width, height, depth, max_value) = (w, h, if kind == 5 { 1 } else { 3 }, mv);
    }

    if width <= 0
        || height <= 0
        || width > WEBP_MAX_DIMENSION
        || height > WEBP_MAX_DIMENSION
        || !(1..=4).contains(&depth)
        || !(1..65536).contains(&max_value)
    {
        return false;
    }

    let sample_size = if max_value > 255 { 2usize } else { 1usize };
    let bytes_per_px = depth as usize * sample_size;
    let pixel_bytes = width as usize * height as usize * bytes_per_px;
    if data.len() < off + pixel_bytes {
        return false;
    }

    let out_depth: usize = if depth == 1 || depth == 3 || !keep_alpha {
        3
    } else {
        4
    };
    let stride = out_depth * width as usize;
    let mut rgb = vec![0u8; stride * height as usize];

    for j in 0..height as usize {
        let in_row = &data[off..off + bytes_per_px * width as usize];
        off += bytes_per_px * width as usize;
        let out_row = &mut rgb[j * stride..(j + 1) * stride];
        if max_value == 255 && depth >= 3 {
            if depth == 3 || keep_alpha {
                out_row.copy_from_slice(in_row);
            } else {
                for i in 0..width as usize {
                    out_row[3 * i] = in_row[4 * i];
                    out_row[3 * i + 1] = in_row[4 * i + 1];
                    out_row[3 * i + 2] = in_row[4 * i + 2];
                }
            }
        } else {
            let round = (max_value as u32) / 2;
            let mut k = 0usize;
            for i in 0..width as usize * depth as usize {
                let mut v = if sample_size == 2 {
                    256u32 * u32::from(in_row[2 * i]) + u32::from(in_row[2 * i + 1])
                } else {
                    u32::from(in_row[i])
                };
                if max_value != 255 {
                    v = (v * 255 + round) / max_value as u32;
                }
                let v = v.min(255) as u8;
                if depth > 2 {
                    if !keep_alpha && depth == 4 && i % 4 == 3 {
                        // skip alpha
                    } else {
                        out_row[k] = v;
                        k += 1;
                    }
                } else if depth == 1 || i % 2 == 0 {
                    out_row[k] = v;
                    out_row[k + 1] = v;
                    out_row[k + 2] = v;
                    k += 3;
                } else if keep_alpha && depth == 2 {
                    out_row[k] = v;
                    k += 1;
                }
            }
        }
    }

    pic.width = width;
    pic.height = height;
    if out_depth == 4 {
        webp_picture_import_rgba(pic, &rgb, stride as i32)
    } else {
        webp_picture_import_rgb(pic, &rgb, stride as i32)
    }
}

/// Decodes a WebP file into `pic`, matching `ReadWebP` (including direct YUV
/// decoding when `pic.use_argb == 0` and optional `ICCP`/`EXIF`/`XMP `
/// extraction through `webp_demux`).
pub fn read_webp(
    data: &[u8],
    pic: &mut WebPPicture<'_>,
    keep_alpha: bool,
    metadata: Option<&mut WebpMetadata>,
) -> bool {
    let mut config = WebPDecoderConfig::default();
    if !webp_init_decoder_config(&mut config) {
        return false;
    }
    if webp_get_features(data, &mut config.input).is_err() {
        return false;
    }
    let has_alpha = keep_alpha && config.input.has_alpha != 0;
    pic.width = config.input.width;
    pic.height = config.input.height;
    if pic.use_argb == 0 {
        pic.colorspace = if has_alpha {
            WebPEncCSP::WEBP_YUV420A
        } else {
            WebPEncCSP::WEBP_YUV420
        };
    }
    if webp_picture_alloc(pic).is_err() {
        return false;
    }
    if pic.use_argb != 0 {
        config.output.colorspace = if cfg!(target_endian = "big") {
            WEBP_CSP_MODE::MODE_ARGB
        } else {
            WEBP_CSP_MODE::MODE_BGRA
        };
    } else {
        config.output.colorspace = if has_alpha {
            WEBP_CSP_MODE::MODE_YUVA
        } else {
            WEBP_CSP_MODE::MODE_YUV
        };
    }
    if webp_decode(data, &mut config).is_err() {
        webp_picture_free(pic);
        return false;
    }

    if pic.use_argb != 0 {
        let WebPDecBufferPlanes::RGBA(rgba) = config.output.u else {
            webp_picture_free(pic);
            return false;
        };
        let src = config.output.storage.region(rgba.rgba.region).unwrap();
        let src_stride = usize::try_from(rgba.stride).unwrap();
        let dst_plane = pic.argb.unwrap();
        let dst_off = dst_plane.offset;
        let dst_stride = usize::try_from(pic.argb_stride).unwrap();
        let dst = pic.argb_storage.region_mut(dst_plane.region).unwrap();
        let width = usize::try_from(pic.width).unwrap();
        let height = usize::try_from(pic.height).unwrap();
        for y in 0..height {
            let srow = &src[rgba.rgba.offset + y * src_stride..];
            let drow = &mut dst[dst_off + y * dst_stride..dst_off + y * dst_stride + width];
            for (x, pixel) in drow.iter_mut().enumerate() {
                let mut val = u32::from_ne_bytes([
                    srow[4 * x],
                    srow[4 * x + 1],
                    srow[4 * x + 2],
                    srow[4 * x + 3],
                ]);
                if !keep_alpha {
                    val |= 0xff00_0000;
                }
                *pixel = val;
            }
        }
    } else {
        let WebPDecBufferPlanes::YUVA(yuv) = config.output.u else {
            webp_picture_free(pic);
            return false;
        };
        let src_y = config.output.storage.region(yuv.y.region).unwrap();
        let src_u = config.output.storage.region(yuv.u.region).unwrap();
        let src_v = config.output.storage.region(yuv.v.region).unwrap();
        let width = usize::try_from(pic.width).unwrap();
        let height = usize::try_from(pic.height).unwrap();
        let uv_width = width.div_ceil(2);
        let uv_height = height.div_ceil(2);

        let sy = usize::try_from(yuv.y_stride).unwrap();
        let dy = usize::try_from(pic.y_stride).unwrap();
        let dy_plane = pic.y.unwrap();
        {
            let dst = pic.yuva.region_mut(dy_plane.region).unwrap();
            for y in 0..height {
                dst[dy_plane.offset + y * dy..dy_plane.offset + y * dy + width]
                    .copy_from_slice(&src_y[yuv.y.offset + y * sy..yuv.y.offset + y * sy + width]);
            }
        }

        let su = usize::try_from(yuv.u_stride).unwrap();
        let sv = usize::try_from(yuv.v_stride).unwrap();
        let duv = usize::try_from(pic.uv_stride).unwrap();
        let du_plane = pic.u.unwrap();
        {
            let dst = pic.yuva.region_mut(du_plane.region).unwrap();
            for y in 0..uv_height {
                dst[du_plane.offset + y * duv..du_plane.offset + y * duv + uv_width]
                    .copy_from_slice(
                        &src_u[yuv.u.offset + y * su..yuv.u.offset + y * su + uv_width],
                    );
            }
        }
        let dv_plane = pic.v.unwrap();
        {
            let dst = pic.yuva.region_mut(dv_plane.region).unwrap();
            for y in 0..uv_height {
                dst[dv_plane.offset + y * duv..dv_plane.offset + y * duv + uv_width]
                    .copy_from_slice(
                        &src_v[yuv.v.offset + y * sv..yuv.v.offset + y * sv + uv_width],
                    );
            }
        }

        if has_alpha {
            let sa_off = yuv.a.unwrap();
            let src_a = config.output.storage.region(sa_off.region).unwrap();
            let sa = usize::try_from(yuv.a_stride).unwrap();
            let da_plane = pic.a.unwrap();
            let da = usize::try_from(pic.a_stride).unwrap();
            let dst = pic.yuva.region_mut(da_plane.region).unwrap();
            for y in 0..height {
                dst[da_plane.offset + y * da..da_plane.offset + y * da + width].copy_from_slice(
                    &src_a[sa_off.offset + y * sa..sa_off.offset + y * sa + width],
                );
            }
        }
    }

    if let Some(meta) = metadata {
        let webp_data = WebPData {
            bytes: Cow::Borrowed(data),
        };
        let Some(dmux) = webp_demux(&webp_data) else {
            webp_picture_free(pic);
            return false;
        };
        let flags = webp_demux_get_i(&dmux, WebPFormatFeature::WEBP_FF_FORMAT_FLAGS);
        if flags & WebPFeatureFlags::ICCP_FLAG.0 != 0
            && let Some(it) = webp_demux_get_chunk(&dmux, *b"ICCP", 1)
        {
            meta.iccp = Some(it.chunk.bytes.to_vec());
        }
        if flags & WebPFeatureFlags::EXIF_FLAG.0 != 0
            && let Some(it) = webp_demux_get_chunk(&dmux, *b"EXIF", 1)
        {
            meta.exif = Some(it.chunk.bytes.to_vec());
        }
        if flags & WebPFeatureFlags::XMP_FLAG.0 != 0
            && let Some(it) = webp_demux_get_chunk(&dmux, *b"XMP ", 1)
        {
            meta.xmp = Some(it.chunk.bytes.to_vec());
        }
    }

    true
}

/// Reads a `.webp`, `.pam`, `.ppm`, or `.pgm` file into `pic`.
pub fn read_picture(
    path: &Path,
    pic: &mut WebPPicture<'_>,
    keep_alpha: bool,
    metadata: Option<&mut WebpMetadata>,
) -> bool {
    let Ok(data) = std::fs::read(path) else {
        return false;
    };
    if data.len() >= 12 && &data[0..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        read_webp(&data, pic, keep_alpha, metadata)
    } else if data.len() >= 2 && data[0] == b'P' && matches!(data[1], b'5'..=b'7') {
        read_pnm(&data, pic, keep_alpha)
    } else {
        false
    }
}

/// Parses a `P7` PAM file emitted by `anim_dump` and returns `(width, height, rgba)`.
pub fn parse_pam_rgba(bytes: &[u8]) -> (usize, usize, Vec<u8>) {
    let marker = b"ENDHDR\n";
    let end = bytes
        .windows(marker.len())
        .position(|w| w == marker)
        .expect("valid PAM header")
        + marker.len();
    let header = std::str::from_utf8(&bytes[..end]).expect("UTF-8 PAM header");
    let mut width = None;
    let mut height = None;
    for line in header.lines() {
        if let Some(v) = line.strip_prefix("WIDTH ") {
            width = Some(v.trim().parse::<usize>().unwrap());
        } else if let Some(v) = line.strip_prefix("HEIGHT ") {
            height = Some(v.trim().parse::<usize>().unwrap());
        }
    }
    let width = width.expect("PAM WIDTH");
    let height = height.expect("PAM HEIGHT");
    let pixels = bytes[end..].to_vec();
    assert_eq!(pixels.len(), width * height * 4);
    (width, height, pixels)
}
