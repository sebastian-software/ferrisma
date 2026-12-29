//! The original libaom and the port, with the same view of both.

use std::ffi::{c_char, c_int, c_uint, c_void, CStr, CString};
use std::mem::{self, MaybeUninit};
use std::ptr::{self, NonNull};
use std::slice;

use ::aom::raw::{
    self, aom_bit_depth_t, aom_codec_ctx_t, aom_codec_cx_pkt_t, aom_codec_dec_cfg_t,
    aom_codec_enc_cfg_t, aom_codec_flags_t, aom_codec_iter_t, aom_codec_stream_info_t, aom_image_t,
    aom_img_fmt_t, AOMD_SET_FRAME_SIZE_LIMIT, AOM_CODEC_CX_FRAME_PKT, AOM_CODEC_OK,
    AOM_CODEC_USE_HIGHBITDEPTH, AOM_DECODER_ABI_VERSION, AOM_ENCODER_ABI_VERSION,
    AOM_IMG_FMT_HIGHBITDEPTH, AOM_IMG_FMT_I420, AOM_IMG_FMT_I422, AOM_IMG_FMT_I444,
    AV1D_SET_OPERATING_POINT, AV1D_SET_OUTPUT_ALL_LAYERS, AV1D_SET_ROW_MT,
    AV1D_SET_SKIP_FILM_GRAIN,
};

use crate::Random;

/// Keeps `src/aom.c` (and its default scalar constructor when `ORACLE_AOM` is unset) linked into
/// every oracle test binary.
pub fn link() {
    original::link();
}

/// Checks that the declarations, version strings, and error strings match the original C libaom.
pub fn check_declarations() {
    assert_eq!(original::sizes(), port::sizes());
    assert_eq!(original::version(), port::version());
    assert_eq!(original::version_str(), port::version_str());
    for err in 0..=9 {
        assert_eq!(
            original::err_to_string(err),
            port::err_to_string(err),
            "error string for code {err}"
        );
    }
}

/// Pixel layout of an input frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PixelFormat {
    I420,
    I422,
    I444,
    Mono,
}

impl PixelFormat {
    pub fn random(random: &mut Random) -> Self {
        match random.below(4) {
            0 => Self::I420,
            1 => Self::I422,
            2 => Self::I444,
            _ => Self::Mono,
        }
    }

    pub fn chroma_shift(self) -> (u32, u32) {
        match self {
            Self::I420 | Self::Mono => (1, 1),
            Self::I422 => (1, 0),
            Self::I444 => (0, 0),
        }
    }

    pub fn aom_fmt(self, depth: u32) -> aom_img_fmt_t {
        let base = match self {
            Self::I420 | Self::Mono => AOM_IMG_FMT_I420,
            Self::I422 => AOM_IMG_FMT_I422,
            Self::I444 => AOM_IMG_FMT_I444,
        };
        if depth > 8 {
            base | AOM_IMG_FMT_HIGHBITDEPTH
        } else {
            base
        }
    }

    pub fn bps(self, depth: u32) -> i32 {
        let base = match self {
            Self::I420 | Self::Mono => 12,
            Self::I422 => 16,
            Self::I444 => 24,
        };
        if depth > 8 {
            base * 2
        } else {
            base
        }
    }

    pub fn profile(self, depth: u32) -> u32 {
        if depth == 12 || self == Self::I422 {
            2
        } else if self == Self::I444 {
            1
        } else {
            0
        }
    }
}

/// An uncompressed YUV frame to pass to both encoders.
#[derive(Clone, Debug)]
pub struct FrameInput {
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub format: PixelFormat,
    /// Raw bytes for Y, U, V (including any per-row padding from `strides`).
    pub planes: [Vec<u8>; 3],
    pub strides: [usize; 3],
}

impl FrameInput {
    /// Generates a deterministic gradient + noise frame, optionally with extra row stride padding.
    pub fn random(random: &mut Random, size: (u32, u32), depth: u32, format: PixelFormat) -> Self {
        let (width, height) = size;
        let sample_bytes = if depth > 8 { 2usize } else { 1usize };
        let max = (1u32 << depth) - 1;
        let (shift_x, shift_y) = format.chroma_shift();
        let plane_count = if format == PixelFormat::Mono { 1 } else { 3 };
        let mut planes = [Vec::new(), Vec::new(), Vec::new()];
        let mut strides = [0usize; 3];
        // libaom requires U and V strides to match; exercise both tight and padded strides.
        let y_pad = if random.once_in(3) {
            random.pick(&[1, 3, 8, 16]) as usize
        } else {
            0
        };
        let uv_pad = if random.once_in(3) {
            random.pick(&[1, 3, 8, 16]) as usize
        } else {
            0
        };
        for plane in 0..plane_count {
            let pw = if plane == 0 {
                width
            } else {
                (width + shift_x) >> shift_x
            } as usize;
            let ph = if plane == 0 {
                height
            } else {
                (height + shift_y) >> shift_y
            } as usize;
            let pad_samples = if plane == 0 { y_pad } else { uv_pad };
            let stride = (pw + pad_samples) * sample_bytes;
            let start = random.below(max + 1);
            let (dx, dy) = (random.below(9), random.below(9));
            let noise = random.pick(&[1, 1, 4, 60, max + 1]);
            let mut data = vec![0u8; ph * stride];
            for y in 0..ph {
                let row = &mut data[y * stride..y * stride + pw * sample_bytes];
                for x in 0..pw {
                    let sample = (start + (x as u32) * dx + (y as u32) * dy + random.below(noise))
                        % (2 * max + 1);
                    let sample = sample.min(2 * max - sample) as u16;
                    if depth > 8 {
                        row[x * 2..x * 2 + 2].copy_from_slice(&sample.to_ne_bytes());
                    } else {
                        row[x] = sample as u8;
                    }
                }
            }
            planes[plane] = data;
            strides[plane] = stride;
        }
        Self {
            width,
            height,
            depth,
            format,
            planes,
            strides,
        }
    }

    /// Shifts each plane slightly to produce a related next frame in a sequence.
    pub fn perturb(&mut self, random: &mut Random) {
        let sample_bytes = if self.depth > 8 { 2usize } else { 1usize };
        let shift = (random.below(5) as usize) * sample_bytes;
        for (plane, &stride) in self.planes.iter_mut().zip(&self.strides) {
            if plane.is_empty() || stride == 0 {
                continue;
            }
            for row in plane.chunks_exact_mut(stride) {
                let amount = shift.min(row.len());
                row.rotate_right(amount);
            }
        }
    }

    /// Builds an `aom_image_t` borrowing `self.planes`. The returned image is only valid while
    /// `self` stays pinned in place and unmodified.
    fn as_aom_image(&self) -> aom_image_t {
        let (shift_x, shift_y) = self.format.chroma_shift();
        // SAFETY: zeros are valid for all fields of `aom_image_t`.
        let mut image: aom_image_t = unsafe { mem::zeroed() };
        image.fmt = self.format.aom_fmt(self.depth);
        image.bit_depth = if self.depth > 8 { 16 } else { 8 };
        image.bps = self.format.bps(self.depth);
        image.monochrome = i32::from(self.format == PixelFormat::Mono);
        image.w = self.width;
        image.h = self.height;
        image.d_w = self.width;
        image.d_h = self.height;
        image.r_w = self.width;
        image.r_h = self.height;
        image.x_chroma_shift = shift_x;
        image.y_chroma_shift = shift_y;
        let plane_count = if self.format == PixelFormat::Mono {
            1
        } else {
            3
        };
        for plane in 0..plane_count {
            image.planes[plane] = self.planes[plane].as_ptr().cast_mut();
            image.stride[plane] = self.strides[plane] as i32;
        }
        image
    }
}

/// A typed encoder or decoder control call.
#[derive(Clone, Copy, Debug)]
pub enum Control {
    Int(c_int, c_int),
    Uint(c_int, c_uint),
}

/// High-level encoder settings applied on top of `aom_codec_enc_config_default`.
#[derive(Clone, Debug)]
pub struct EncodeConfig {
    pub usage: u32,
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub format: PixelFormat,
    pub threads: u32,
    pub end_usage: u32,
    pub target_bitrate: u32,
    pub min_quantizer: u32,
    pub max_quantizer: u32,
    pub lag_in_frames: u32,
    pub limit: u32,
    pub kf_max_dist: u32,
    pub use_fixed_qp_offsets: u32,
}

impl EncodeConfig {
    pub fn apply(&self, cfg: &mut aom_codec_enc_cfg_t) {
        cfg.g_w = self.width;
        cfg.g_h = self.height;
        cfg.g_profile = self.format.profile(self.depth);
        cfg.g_bit_depth = self.depth as aom_bit_depth_t;
        cfg.g_input_bit_depth = self.depth;
        cfg.monochrome = u32::from(self.format == PixelFormat::Mono);
        cfg.g_threads = self.threads;
        cfg.rc_end_usage = self.end_usage;
        cfg.rc_target_bitrate = self.target_bitrate;
        cfg.rc_min_quantizer = self.min_quantizer;
        cfg.rc_max_quantizer = self.max_quantizer;
        cfg.g_lag_in_frames = self.lag_in_frames;
        cfg.g_limit = self.limit;
        cfg.kf_max_dist = self.kf_max_dist;
        cfg.use_fixed_qp_offsets = self.use_fixed_qp_offsets;
    }

    pub fn flags(&self) -> aom_codec_flags_t {
        if self.depth > 8 {
            AOM_CODEC_USE_HIGHBITDEPTH
        } else {
            0
        }
    }
}

/// One packet returned by `aom_codec_get_cx_data`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Packet {
    pub kind: c_int,
    pub pts: i64,
    pub duration: u64,
    pub flags: u32,
    pub data: Vec<u8>,
}

/// Stream information returned by `aom_codec_peek_stream_info` or `aom_codec_get_stream_info`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StreamInfo {
    pub w: u32,
    pub h: u32,
    pub is_kf: u32,
    pub number_spatial_layers: u32,
    pub number_temporal_layers: u32,
    pub is_annexb: u32,
}

impl From<aom_codec_stream_info_t> for StreamInfo {
    fn from(si: aom_codec_stream_info_t) -> Self {
        Self {
            w: si.w,
            h: si.h,
            is_kf: si.is_kf,
            number_spatial_layers: si.number_spatial_layers,
            number_temporal_layers: si.number_temporal_layers,
            is_annexb: si.is_annexb,
        }
    }
}

/// Settings for both libaom decoders.
#[derive(Clone, Copy, Debug)]
pub struct DecodeConfig {
    pub threads: u32,
    pub allow_lowbitdepth: u32,
    pub frame_size_limit: u32,
    pub operating_point: c_int,
    pub output_all_layers: bool,
    pub row_mt: bool,
    pub skip_film_grain: bool,
}

impl Default for DecodeConfig {
    fn default() -> Self {
        Self {
            threads: 1,
            allow_lowbitdepth: 1,
            frame_size_limit: 0,
            operating_point: 0,
            output_all_layers: true,
            row_mt: true,
            skip_film_grain: false,
        }
    }
}

impl DecodeConfig {
    pub fn random(random: &mut Random) -> Self {
        let layers = random.once_in(4);
        Self {
            threads: random.pick(&[1, 1, 1, 2, 4]),
            allow_lowbitdepth: u32::from(!random.once_in(6)),
            frame_size_limit: if random.once_in(16) { 100 * 100 } else { 0 },
            operating_point: if layers { random.below(4) as c_int } else { 0 },
            output_all_layers: !layers || random.once_in(3),
            row_mt: !random.once_in(4),
            skip_film_grain: random.once_in(6),
        }
    }

    /// With multiple decoder threads, a corrupt tile can abort mid-frame while other tile
    /// workers write different amounts of the reference buffer before stopping, making later
    /// frames depend on thread scheduling in the original too.
    pub fn for_damaged_streams(self) -> Self {
        Self { threads: 1, ..self }
    }
}

/// Everything returned by `aom_codec_get_frame`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedFrame {
    pub fmt: u32,
    pub size: (u32, u32),
    pub depth: u32,
    pub monochrome: bool,
    pub chroma_shift: (u32, u32),
    pub color: (u32, u32, u32, u32, u32),
    pub spatial_id: i32,
    pub temporal_id: i32,
    pub metadata: Vec<(u32, Vec<u8>)>,
    /// Tightly packed plane bytes (no stride padding).
    pub planes: [Vec<u8>; 3],
}

/// Extracts tight plane bytes from a decoded `aom_image_t` view.
///
/// # Safety
///
/// `planes` and `strides` must describe a valid decoded `aom_image_t` with the given geometry.
unsafe fn extract_planes(
    planes: [*const u8; 3],
    strides: [i32; 3],
    fmt: u32,
    size: (u32, u32),
    monochrome: bool,
    chroma_shift: (u32, u32),
) -> [Vec<u8>; 3] {
    let sample_bytes = if fmt & AOM_IMG_FMT_HIGHBITDEPTH != 0 {
        2usize
    } else {
        1usize
    };
    let mut index = 0usize;
    planes.map(|ptr| {
        let plane = index;
        index += 1;
        if ptr.is_null() || (plane > 0 && monochrome) {
            return Vec::new();
        }
        let width = if plane == 0 {
            size.0
        } else {
            (size.0 + chroma_shift.0) >> chroma_shift.0
        } as usize;
        let height = if plane == 0 {
            size.1
        } else {
            (size.1 + chroma_shift.1) >> chroma_shift.1
        } as usize;
        let stride = strides[plane] as isize;
        let row_bytes = width * sample_bytes;
        let mut out = Vec::with_capacity(row_bytes * height);
        for y in 0..height {
            // SAFETY: each row lies inside the allocated plane buffer.
            let row = unsafe { slice::from_raw_parts(ptr.offset(y as isize * stride), row_bytes) };
            out.extend_from_slice(row);
        }
        out
    })
}

/// Converts a C string pointer into an owned `String` if non-null.
///
/// # Safety
///
/// `ptr` must be null or point to a valid NUL-terminated string.
unsafe fn opt_cstr(ptr: *const c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    // SAFETY: caller guarantees `ptr` is a valid NUL-terminated string.
    Some(
        unsafe { CStr::from_ptr(ptr) }
            .to_string_lossy()
            .into_owned(),
    )
}

mod original {
    use super::*;

    #[repr(C)]
    struct OracleAomPacket {
        kind: c_int,
        pts: i64,
        duration: u64,
        flags: u32,
        buf: *const u8,
        sz: usize,
    }

    #[repr(C)]
    struct OracleAomImage {
        fmt: u32,
        d_w: u32,
        d_h: u32,
        bit_depth: u32,
        monochrome: c_int,
        x_chroma_shift: u32,
        y_chroma_shift: u32,
        cp: u32,
        tc: u32,
        mc: u32,
        range: u32,
        csp: u32,
        spatial_id: c_int,
        temporal_id: c_int,
        planes: [*const u8; 3],
        stride: [c_int; 3],
        num_metadata: usize,
        img: *const c_void,
    }

    extern "C" {
        fn oracle_aom_link();
        fn oracle_aom_version() -> c_int;
        fn oracle_aom_version_str() -> *const c_char;
        fn oracle_aom_err_to_string(err: c_int) -> *const c_char;
        fn oracle_aom_sizes(sizes: *mut usize);
        fn oracle_aom_enc_config_default(usage: c_uint, cfg: *mut aom_codec_enc_cfg_t) -> c_int;
        fn oracle_aom_enc_init(
            cfg: *const aom_codec_enc_cfg_t,
            flags: aom_codec_flags_t,
            err_out: *mut c_int,
        ) -> *mut c_void;
        fn oracle_aom_enc_config_set(ctx: *mut c_void, cfg: *const aom_codec_enc_cfg_t) -> c_int;
        fn oracle_aom_control_int(ctx: *mut c_void, ctrl_id: c_int, value: c_int) -> c_int;
        fn oracle_aom_control_uint(ctx: *mut c_void, ctrl_id: c_int, value: c_uint) -> c_int;
        fn oracle_aom_set_option(
            ctx: *mut c_void,
            name: *const c_char,
            value: *const c_char,
        ) -> c_int;
        fn oracle_aom_encode(
            ctx: *mut c_void,
            img: *const aom_image_t,
            pts: i64,
            duration: u64,
            flags: u32,
        ) -> c_int;
        fn oracle_aom_get_cx_data(
            ctx: *mut c_void,
            iter: *mut aom_codec_iter_t,
            out: *mut OracleAomPacket,
        ) -> c_int;
        fn oracle_aom_peek_stream_info(
            data: *const u8,
            size: usize,
            si: *mut aom_codec_stream_info_t,
        ) -> c_int;
        fn oracle_aom_dec_init(
            cfg: *const aom_codec_dec_cfg_t,
            flags: aom_codec_flags_t,
            err_out: *mut c_int,
        ) -> *mut c_void;
        fn oracle_aom_decode(ctx: *mut c_void, data: *const u8, size: usize) -> c_int;
        fn oracle_aom_get_frame(
            ctx: *mut c_void,
            iter: *mut aom_codec_iter_t,
            out: *mut OracleAomImage,
        ) -> c_int;
        fn oracle_aom_img_metadata(
            img: *const c_void,
            index: usize,
            type_out: *mut u32,
            sz_out: *mut usize,
        ) -> *const u8;
        fn oracle_aom_get_stream_info(ctx: *mut c_void, si: *mut aom_codec_stream_info_t) -> c_int;
        fn oracle_aom_error(ctx: *const c_void) -> *const c_char;
        fn oracle_aom_error_detail(ctx: *const c_void) -> *const c_char;
        fn oracle_aom_destroy(ctx: *mut c_void) -> c_int;
    }

    pub fn link() {
        // SAFETY: no-op C function.
        unsafe { oracle_aom_link() };
    }

    pub fn version() -> c_int {
        // SAFETY: returns a constant.
        unsafe { oracle_aom_version() }
    }

    pub fn version_str() -> String {
        // SAFETY: returns a static NUL-terminated string.
        unsafe { opt_cstr(oracle_aom_version_str()) }.unwrap()
    }

    pub fn err_to_string(err: c_int) -> String {
        // SAFETY: returns a static NUL-terminated string.
        unsafe { opt_cstr(oracle_aom_err_to_string(err)) }.unwrap()
    }

    pub fn sizes() -> [usize; 6] {
        let mut sizes = [0; 6];
        // SAFETY: writes 6 `usize` values.
        unsafe { oracle_aom_sizes(sizes.as_mut_ptr()) };
        sizes
    }

    pub fn enc_config_default(usage: u32) -> Result<aom_codec_enc_cfg_t, c_int> {
        let mut cfg = MaybeUninit::zeroed();
        // SAFETY: `cfg` is valid for writes.
        let err = unsafe { oracle_aom_enc_config_default(usage, cfg.as_mut_ptr()) };
        if err == AOM_CODEC_OK as c_int {
            // SAFETY: libaom initialized `cfg` on `AOM_CODEC_OK`.
            Ok(unsafe { cfg.assume_init() })
        } else {
            Err(err)
        }
    }

    pub fn peek_stream_info(data: &[u8]) -> Result<StreamInfo, c_int> {
        let mut si = MaybeUninit::zeroed();
        // SAFETY: `data` and `si` are valid for the call.
        let err =
            unsafe { oracle_aom_peek_stream_info(data.as_ptr(), data.len(), si.as_mut_ptr()) };
        if err == AOM_CODEC_OK as c_int {
            // SAFETY: libaom initialized `si` on `AOM_CODEC_OK`.
            Ok(unsafe { si.assume_init() }.into())
        } else {
            Err(err)
        }
    }

    pub struct Context(NonNull<c_void>);

    impl Context {
        pub fn open_encoder(
            cfg: &aom_codec_enc_cfg_t,
            flags: aom_codec_flags_t,
        ) -> Result<Self, c_int> {
            let mut err = 0;
            // SAFETY: `cfg` and `err` are valid.
            let ctx = unsafe { oracle_aom_enc_init(cfg, flags, &mut err) };
            match NonNull::new(ctx) {
                Some(ctx) if err == AOM_CODEC_OK as c_int => Ok(Self(ctx)),
                _ => Err(err),
            }
        }

        pub fn open_decoder(
            cfg: &aom_codec_dec_cfg_t,
            flags: aom_codec_flags_t,
        ) -> Result<Self, c_int> {
            let mut err = 0;
            // SAFETY: `cfg` and `err` are valid.
            let ctx = unsafe { oracle_aom_dec_init(cfg, flags, &mut err) };
            match NonNull::new(ctx) {
                Some(ctx) if err == AOM_CODEC_OK as c_int => Ok(Self(ctx)),
                _ => Err(err),
            }
        }

        pub fn set_config(&mut self, cfg: &aom_codec_enc_cfg_t) -> Result<(), c_int> {
            // SAFETY: context and config are valid.
            let err = unsafe { oracle_aom_enc_config_set(self.0.as_ptr(), cfg) };
            if err == AOM_CODEC_OK as c_int {
                Ok(())
            } else {
                Err(err)
            }
        }

        pub fn control(&mut self, control: Control) -> Result<(), c_int> {
            // SAFETY: context is valid and `Control` matches the C variadic type.
            let err = unsafe {
                match control {
                    Control::Int(id, value) => oracle_aom_control_int(self.0.as_ptr(), id, value),
                    Control::Uint(id, value) => oracle_aom_control_uint(self.0.as_ptr(), id, value),
                }
            };
            if err == AOM_CODEC_OK as c_int {
                Ok(())
            } else {
                Err(err)
            }
        }

        pub fn set_option(&mut self, name: &CStr, value: &CStr) -> Result<(), c_int> {
            // SAFETY: context and strings are valid.
            let err =
                unsafe { oracle_aom_set_option(self.0.as_ptr(), name.as_ptr(), value.as_ptr()) };
            if err == AOM_CODEC_OK as c_int {
                Ok(())
            } else {
                Err(err)
            }
        }

        pub fn encode(
            &mut self,
            frame: Option<&FrameInput>,
            pts: i64,
            duration: u64,
            flags: u32,
        ) -> Result<Vec<Packet>, c_int> {
            let raw_img = frame.map(FrameInput::as_aom_image);
            let img_ptr = raw_img.as_ref().map_or(ptr::null(), |img| img);
            // SAFETY: context and `img_ptr` (borrowing `frame`) are valid for the call.
            let err = unsafe { oracle_aom_encode(self.0.as_ptr(), img_ptr, pts, duration, flags) };
            if err != AOM_CODEC_OK as c_int {
                return Err(err);
            }
            let mut packets = Vec::new();
            let mut iter: aom_codec_iter_t = ptr::null();
            loop {
                let mut pkt = MaybeUninit::<OracleAomPacket>::zeroed();
                // SAFETY: context, iterator, and output slot are valid.
                let has_pkt =
                    unsafe { oracle_aom_get_cx_data(self.0.as_ptr(), &mut iter, pkt.as_mut_ptr()) };
                if has_pkt == 0 {
                    break;
                }
                // SAFETY: `oracle_aom_get_cx_data` filled `pkt` when returning non-zero.
                let pkt = unsafe { pkt.assume_init() };
                let data = if pkt.kind == AOM_CODEC_CX_FRAME_PKT as c_int && pkt.sz > 0 {
                    // SAFETY: packet payload stays valid until the next encoder call.
                    unsafe { slice::from_raw_parts(pkt.buf, pkt.sz) }.to_vec()
                } else {
                    Vec::new()
                };
                packets.push(Packet {
                    kind: pkt.kind,
                    pts: pkt.pts,
                    duration: pkt.duration,
                    flags: pkt.flags,
                    data,
                });
            }
            Ok(packets)
        }

        pub fn decode(&mut self, data: Option<&[u8]>) -> Result<Vec<DecodedFrame>, c_int> {
            let (ptr, len) = match data {
                Some(bytes) => (bytes.as_ptr(), bytes.len()),
                None => (ptr::null(), 0),
            };
            // SAFETY: context and buffer are valid for the call.
            let err = unsafe { oracle_aom_decode(self.0.as_ptr(), ptr, len) };
            if err != AOM_CODEC_OK as c_int {
                return Err(err);
            }
            let mut frames = Vec::new();
            let mut iter: aom_codec_iter_t = ptr::null();
            loop {
                let mut view = MaybeUninit::<OracleAomImage>::zeroed();
                // SAFETY: context, iterator, and output view are valid.
                let has_frame =
                    unsafe { oracle_aom_get_frame(self.0.as_ptr(), &mut iter, view.as_mut_ptr()) };
                if has_frame == 0 {
                    break;
                }
                // SAFETY: `oracle_aom_get_frame` filled `view`, and buffers stay valid until the
                // next decoder call.
                let view = unsafe { view.assume_init() };
                let size = (view.d_w, view.d_h);
                let monochrome = view.monochrome != 0;
                let chroma_shift = (view.x_chroma_shift, view.y_chroma_shift);
                let mut metadata = Vec::with_capacity(view.num_metadata);
                for index in 0..view.num_metadata {
                    let (mut kind, mut sz) = (0u32, 0usize);
                    // SAFETY: `view.img` is valid and `index < view.num_metadata`.
                    let payload =
                        unsafe { oracle_aom_img_metadata(view.img, index, &mut kind, &mut sz) };
                    let bytes = if payload.is_null() || sz == 0 {
                        Vec::new()
                    } else {
                        // SAFETY: payload is valid for `sz` bytes.
                        unsafe { slice::from_raw_parts(payload, sz) }.to_vec()
                    };
                    metadata.push((kind, bytes));
                }
                // SAFETY: plane pointers and strides come from the decoded `aom_image_t`.
                let planes = unsafe {
                    extract_planes(
                        view.planes,
                        view.stride,
                        view.fmt,
                        size,
                        monochrome,
                        chroma_shift,
                    )
                };
                frames.push(DecodedFrame {
                    fmt: view.fmt,
                    size,
                    depth: view.bit_depth,
                    monochrome,
                    chroma_shift,
                    color: (view.cp, view.tc, view.mc, view.range, view.csp),
                    spatial_id: view.spatial_id,
                    temporal_id: view.temporal_id,
                    metadata,
                    planes,
                });
            }
            Ok(frames)
        }

        pub fn stream_info(&mut self) -> Result<StreamInfo, c_int> {
            let mut si = MaybeUninit::zeroed();
            // SAFETY: context and output struct are valid.
            let err = unsafe { oracle_aom_get_stream_info(self.0.as_ptr(), si.as_mut_ptr()) };
            if err == AOM_CODEC_OK as c_int {
                // SAFETY: libaom initialized `si` on `AOM_CODEC_OK`.
                Ok(unsafe { si.assume_init() }.into())
            } else {
                Err(err)
            }
        }

        pub fn error(&self) -> String {
            // SAFETY: context is valid.
            unsafe { opt_cstr(oracle_aom_error(self.0.as_ptr())) }.unwrap()
        }

        pub fn error_detail(&self) -> Option<String> {
            // SAFETY: context is valid.
            unsafe { opt_cstr(oracle_aom_error_detail(self.0.as_ptr())) }
        }
    }

    impl Drop for Context {
        fn drop(&mut self) {
            // SAFETY: `self` exclusively owns the context.
            let err = unsafe { oracle_aom_destroy(self.0.as_ptr()) };
            assert_eq!(err, AOM_CODEC_OK as c_int, "original aom_codec_destroy");
        }
    }
}

mod port {
    use super::*;

    pub fn version() -> c_int {
        raw::aom_codec_version()
    }

    pub fn version_str() -> String {
        // SAFETY: returns a static NUL-terminated string.
        unsafe { opt_cstr(raw::aom_codec_version_str()) }.unwrap()
    }

    pub fn err_to_string(err: c_int) -> String {
        // SAFETY: returns a static NUL-terminated string.
        unsafe { opt_cstr(raw::aom_codec_err_to_string(err as raw::aom_codec_err_t)) }.unwrap()
    }

    pub fn sizes() -> [usize; 6] {
        [
            size_of::<aom_codec_enc_cfg_t>(),
            size_of::<aom_codec_dec_cfg_t>(),
            size_of::<aom_image_t>(),
            size_of::<aom_codec_stream_info_t>(),
            size_of::<aom_codec_cx_pkt_t>(),
            size_of::<aom_codec_ctx_t>(),
        ]
    }

    pub fn enc_config_default(usage: u32) -> Result<aom_codec_enc_cfg_t, c_int> {
        let mut cfg = MaybeUninit::zeroed();
        // SAFETY: `cfg` is valid for writes.
        let err = unsafe {
            raw::aom_codec_enc_config_default(raw::aom_codec_av1_cx(), cfg.as_mut_ptr(), usage)
        };
        if err == AOM_CODEC_OK {
            // SAFETY: libaom initialized `cfg` on `AOM_CODEC_OK`.
            Ok(unsafe { cfg.assume_init() })
        } else {
            Err(err as c_int)
        }
    }

    pub fn peek_stream_info(data: &[u8]) -> Result<StreamInfo, c_int> {
        let mut si = MaybeUninit::zeroed();
        // SAFETY: `data` and `si` are valid for the call.
        let err = unsafe {
            raw::aom_codec_peek_stream_info(
                raw::aom_codec_av1_dx(),
                data.as_ptr(),
                data.len(),
                si.as_mut_ptr(),
            )
        };
        if err == AOM_CODEC_OK {
            // SAFETY: libaom initialized `si` on `AOM_CODEC_OK`.
            Ok(unsafe { si.assume_init() }.into())
        } else {
            Err(err as c_int)
        }
    }

    pub struct Context(aom_codec_ctx_t);

    impl Context {
        pub fn open_encoder(
            cfg: &aom_codec_enc_cfg_t,
            flags: aom_codec_flags_t,
        ) -> Result<Self, c_int> {
            // SAFETY: zeroed context is initialized by `aom_codec_enc_init_ver`.
            unsafe {
                let mut ctx: aom_codec_ctx_t = mem::zeroed();
                let err = raw::aom_codec_enc_init_ver(
                    &mut ctx,
                    raw::aom_codec_av1_cx(),
                    cfg,
                    flags,
                    AOM_ENCODER_ABI_VERSION,
                );
                if err == AOM_CODEC_OK {
                    Ok(Self(ctx))
                } else {
                    Err(err as c_int)
                }
            }
        }

        pub fn open_decoder(
            cfg: &aom_codec_dec_cfg_t,
            flags: aom_codec_flags_t,
        ) -> Result<Self, c_int> {
            // SAFETY: zeroed context is initialized by `aom_codec_dec_init_ver`.
            unsafe {
                let mut ctx: aom_codec_ctx_t = mem::zeroed();
                let err = raw::aom_codec_dec_init_ver(
                    &mut ctx,
                    raw::aom_codec_av1_dx(),
                    cfg,
                    flags,
                    AOM_DECODER_ABI_VERSION,
                );
                if err == AOM_CODEC_OK {
                    Ok(Self(ctx))
                } else {
                    Err(err as c_int)
                }
            }
        }

        pub fn set_config(&mut self, cfg: &aom_codec_enc_cfg_t) -> Result<(), c_int> {
            // SAFETY: context and config are valid.
            let err = unsafe { raw::aom_codec_enc_config_set(&mut self.0, cfg) };
            if err == AOM_CODEC_OK {
                Ok(())
            } else {
                Err(err as c_int)
            }
        }

        pub fn control(&mut self, control: Control) -> Result<(), c_int> {
            // SAFETY: context is valid and `Control` matches the C variadic type.
            let err = unsafe {
                match control {
                    Control::Int(id, value) => raw::aom_codec_control(&mut self.0, id, value),
                    Control::Uint(id, value) => raw::aom_codec_control(&mut self.0, id, value),
                }
            };
            if err == AOM_CODEC_OK {
                Ok(())
            } else {
                Err(err as c_int)
            }
        }

        pub fn set_option(&mut self, name: &CStr, value: &CStr) -> Result<(), c_int> {
            // SAFETY: context and strings are valid.
            let err =
                unsafe { raw::aom_codec_set_option(&mut self.0, name.as_ptr(), value.as_ptr()) };
            if err == AOM_CODEC_OK {
                Ok(())
            } else {
                Err(err as c_int)
            }
        }

        pub fn encode(
            &mut self,
            frame: Option<&FrameInput>,
            pts: i64,
            duration: u64,
            flags: u32,
        ) -> Result<Vec<Packet>, c_int> {
            let raw_img = frame.map(FrameInput::as_aom_image);
            let img_ptr = raw_img.as_ref().map_or(ptr::null(), |img| img);
            // SAFETY: context and `img_ptr` (borrowing `frame`) are valid for the call.
            let err = unsafe {
                raw::aom_codec_encode(
                    &mut self.0,
                    img_ptr,
                    pts,
                    duration,
                    flags as raw::aom_enc_frame_flags_t,
                )
            };
            if err != AOM_CODEC_OK {
                return Err(err as c_int);
            }
            let mut packets = Vec::new();
            let mut iter: aom_codec_iter_t = ptr::null();
            loop {
                // SAFETY: context and iterator are valid; returned packet stays valid until the
                // next encoder call.
                let pkt = unsafe { raw::aom_codec_get_cx_data(&mut self.0, &mut iter) };
                let Some(pkt) = (unsafe { pkt.as_ref() }) else {
                    break;
                };
                if pkt.kind == AOM_CODEC_CX_FRAME_PKT {
                    // SAFETY: `pkt.kind == AOM_CODEC_CX_FRAME_PKT` selects the `frame` union field.
                    let frame = unsafe { pkt.data.frame };
                    let data = if frame.sz > 0 {
                        // SAFETY: payload buffer is valid for `frame.sz` bytes.
                        unsafe { slice::from_raw_parts(frame.buf.cast::<u8>(), frame.sz) }.to_vec()
                    } else {
                        Vec::new()
                    };
                    packets.push(Packet {
                        kind: pkt.kind as c_int,
                        pts: frame.pts,
                        duration: frame.duration,
                        flags: frame.flags,
                        data,
                    });
                } else {
                    packets.push(Packet {
                        kind: pkt.kind as c_int,
                        pts: 0,
                        duration: 0,
                        flags: 0,
                        data: Vec::new(),
                    });
                }
            }
            Ok(packets)
        }

        pub fn decode(&mut self, data: Option<&[u8]>) -> Result<Vec<DecodedFrame>, c_int> {
            let (ptr, len) = match data {
                Some(bytes) => (bytes.as_ptr(), bytes.len()),
                None => (ptr::null(), 0),
            };
            // SAFETY: context and buffer are valid for the call.
            let err = unsafe { raw::aom_codec_decode(&mut self.0, ptr, len, ptr::null_mut()) };
            if err != AOM_CODEC_OK {
                return Err(err as c_int);
            }
            let mut frames = Vec::new();
            let mut iter: aom_codec_iter_t = ptr::null();
            loop {
                // SAFETY: context and iterator are valid; image stays valid until next call.
                let img = unsafe { raw::aom_codec_get_frame(&mut self.0, &mut iter) };
                let Some(img) = (unsafe { img.as_ref() }) else {
                    break;
                };
                let size = (img.d_w, img.d_h);
                let monochrome = img.monochrome != 0;
                let chroma_shift = (img.x_chroma_shift, img.y_chroma_shift);
                // SAFETY: `img` is a valid decoded `aom_image_t`.
                let num_metadata = unsafe { raw::aom_img_num_metadata(img) };
                let mut metadata = Vec::with_capacity(num_metadata);
                for index in 0..num_metadata {
                    // SAFETY: `img` is valid and `index < num_metadata`.
                    let meta = unsafe { raw::aom_img_get_metadata(img, index) };
                    if let Some(meta) = unsafe { meta.as_ref() } {
                        let bytes = if meta.payload.is_null() || meta.sz == 0 {
                            Vec::new()
                        } else {
                            // SAFETY: payload is valid for `meta.sz` bytes.
                            unsafe { slice::from_raw_parts(meta.payload, meta.sz) }.to_vec()
                        };
                        metadata.push((meta.type_0, bytes));
                    }
                }
                let plane_ptrs = [
                    img.planes[0].cast_const(),
                    img.planes[1].cast_const(),
                    img.planes[2].cast_const(),
                ];
                let strides = [img.stride[0], img.stride[1], img.stride[2]];
                // SAFETY: plane pointers and strides come from the decoded `aom_image_t`.
                let planes = unsafe {
                    extract_planes(plane_ptrs, strides, img.fmt, size, monochrome, chroma_shift)
                };
                frames.push(DecodedFrame {
                    fmt: img.fmt,
                    size,
                    depth: img.bit_depth,
                    monochrome,
                    chroma_shift,
                    color: (img.cp, img.tc, img.mc, img.range, img.csp),
                    spatial_id: img.spatial_id,
                    temporal_id: img.temporal_id,
                    metadata,
                    planes,
                });
            }
            Ok(frames)
        }

        pub fn stream_info(&mut self) -> Result<StreamInfo, c_int> {
            let mut si = MaybeUninit::zeroed();
            // SAFETY: context and output struct are valid.
            let err = unsafe { raw::aom_codec_get_stream_info(&mut self.0, si.as_mut_ptr()) };
            if err == AOM_CODEC_OK {
                // SAFETY: libaom initialized `si` on `AOM_CODEC_OK`.
                Ok(unsafe { si.assume_init() }.into())
            } else {
                Err(err as c_int)
            }
        }

        pub fn error(&self) -> String {
            // SAFETY: context is valid.
            unsafe { opt_cstr(raw::aom_codec_error(&self.0)) }.unwrap()
        }

        pub fn error_detail(&self) -> Option<String> {
            // SAFETY: context is valid.
            unsafe { opt_cstr(raw::aom_codec_error_detail(&self.0)) }
        }
    }

    impl Drop for Context {
        fn drop(&mut self) {
            // SAFETY: `self` exclusively owns the context.
            let err = unsafe { raw::aom_codec_destroy(&mut self.0) };
            assert_eq!(err, AOM_CODEC_OK, "port aom_codec_destroy");
        }
    }
}

/// Returns the default encoder configuration from both sides after asserting they are identical.
pub fn default_enc_config(usage: u32) -> Result<aom_codec_enc_cfg_t, c_int> {
    let orig = original::enc_config_default(usage);
    let port = port::enc_config_default(usage);
    assert_eq!(
        orig.as_ref().err(),
        port.as_ref().err(),
        "enc_config_default({usage})"
    );
    let (orig, port) = (orig?, port?);
    // Compare key fields rather than raw struct bytes (which can hold padding).
    assert_eq!(orig.g_usage, port.g_usage);
    assert_eq!(orig.g_threads, port.g_threads);
    assert_eq!(orig.g_profile, port.g_profile);
    assert_eq!(orig.g_w, port.g_w);
    assert_eq!(orig.g_h, port.g_h);
    assert_eq!(orig.g_bit_depth, port.g_bit_depth);
    assert_eq!(orig.g_lag_in_frames, port.g_lag_in_frames);
    assert_eq!(orig.rc_end_usage, port.rc_end_usage);
    assert_eq!(orig.rc_target_bitrate, port.rc_target_bitrate);
    assert_eq!(orig.rc_min_quantizer, port.rc_min_quantizer);
    assert_eq!(orig.rc_max_quantizer, port.rc_max_quantizer);
    assert_eq!(orig.kf_mode, port.kf_mode);
    assert_eq!(orig.kf_min_dist, port.kf_min_dist);
    assert_eq!(orig.kf_max_dist, port.kf_max_dist);
    Ok(orig)
}

/// Encodes with both the original C libaom and the Rust port side by side.
pub struct EncoderPair {
    original: original::Context,
    port: port::Context,
}

impl EncoderPair {
    /// Opens both encoders from `EncodeConfig`. Returns `Err(code)` if both refuse the config.
    pub fn open(config: &EncodeConfig) -> Result<Self, c_int> {
        let mut cfg = default_enc_config(config.usage)?;
        config.apply(&mut cfg);
        Self::open_raw(&cfg, config.flags())
    }

    /// Opens both encoders from a raw `aom_codec_enc_cfg_t`.
    pub fn open_raw(cfg: &aom_codec_enc_cfg_t, flags: aom_codec_flags_t) -> Result<Self, c_int> {
        let orig = original::Context::open_encoder(cfg, flags);
        let port = port::Context::open_encoder(cfg, flags);
        assert_eq!(
            orig.as_ref().err(),
            port.as_ref().err(),
            "aom_codec_enc_init"
        );
        Ok(Self {
            original: orig?,
            port: port?,
        })
    }

    pub fn set_config(&mut self, cfg: &aom_codec_enc_cfg_t) -> Result<(), c_int> {
        let orig = self.original.set_config(cfg);
        let port = self.port.set_config(cfg);
        assert_eq!(orig, port, "aom_codec_enc_config_set");
        if orig.is_err() {
            assert_eq!(
                self.original.error(),
                self.port.error(),
                "enc_config_set error"
            );
            assert_eq!(
                self.original.error_detail(),
                self.port.error_detail(),
                "enc_config_set detail"
            );
        }
        orig
    }

    pub fn control(&mut self, control: Control) -> Result<(), c_int> {
        let orig = self.original.control(control);
        let port = self.port.control(control);
        assert_eq!(orig, port, "aom_codec_control({control:?})");
        if orig.is_err() {
            assert_eq!(self.original.error(), self.port.error(), "control error");
            assert_eq!(
                self.original.error_detail(),
                self.port.error_detail(),
                "control detail"
            );
        }
        orig
    }

    pub fn set_option(&mut self, name: &str, value: &str) -> Result<(), c_int> {
        let name_c = CString::new(name).unwrap();
        let value_c = CString::new(value).unwrap();
        let orig = self.original.set_option(&name_c, &value_c);
        let port = self.port.set_option(&name_c, &value_c);
        assert_eq!(orig, port, "aom_codec_set_option({name:?}, {value:?})");
        if orig.is_err() {
            assert_eq!(self.original.error(), self.port.error(), "set_option error");
            assert_eq!(
                self.original.error_detail(),
                self.port.error_detail(),
                "set_option detail"
            );
        }
        orig
    }

    pub fn encode(
        &mut self,
        frame: Option<&FrameInput>,
        pts: i64,
        duration: u64,
        flags: u32,
    ) -> Result<Vec<Packet>, c_int> {
        let orig = self.original.encode(frame, pts, duration, flags);
        let port = self.port.encode(frame, pts, duration, flags);
        assert_eq!(orig.as_ref().err(), port.as_ref().err(), "aom_codec_encode");
        if orig.is_err() {
            assert_eq!(self.original.error(), self.port.error(), "encode error");
            assert_eq!(
                self.original.error_detail(),
                self.port.error_detail(),
                "encode detail"
            );
            return orig;
        }
        let (orig, port) = (orig.unwrap(), port.unwrap());
        assert_eq!(orig.len(), port.len(), "encoded packet count");
        for (index, (a, b)) in orig.iter().zip(&port).enumerate() {
            assert_eq!(
                (a.kind, a.pts, a.duration, a.flags),
                (b.kind, b.pts, b.duration, b.flags),
                "packet {index} metadata"
            );
            if a.data != b.data {
                let diff = a.data.iter().zip(&b.data).position(|(x, y)| x != y);
                panic!(
                    "packet {index} data differs: original {} bytes, port {} bytes, first diff at {diff:?}",
                    a.data.len(),
                    b.data.len()
                );
            }
        }
        Ok(orig)
    }

    /// Flushes remaining packets from both encoders until neither produces any more.
    pub fn flush(&mut self, pts: i64) -> Result<Vec<Packet>, c_int> {
        let mut all = Vec::new();
        loop {
            let packets = self.encode(None, pts, 1, 0)?;
            if packets.is_empty() {
                return Ok(all);
            }
            all.extend(packets);
        }
    }
}

/// Counts of decoded frames and errors observed by a [`DecoderPair`].
#[derive(Clone, Copy, Debug, Default)]
pub struct DecodeCount {
    pub frames: u32,
    pub errors: u32,
}

/// Decodes with both the original C libaom and the Rust port side by side.
pub struct DecoderPair {
    original: original::Context,
    port: port::Context,
    pub count: DecodeCount,
}

impl DecoderPair {
    /// Opens both decoders and applies the controls in `config`. Returns `None` if both refuse the
    /// settings.
    pub fn open(config: &DecodeConfig) -> Option<Self> {
        let raw_cfg = aom_codec_dec_cfg_t {
            threads: config.threads,
            w: 0,
            h: 0,
            allow_lowbitdepth: config.allow_lowbitdepth,
        };
        let orig = original::Context::open_decoder(&raw_cfg, 0);
        let port = port::Context::open_decoder(&raw_cfg, 0);
        assert_eq!(
            orig.as_ref().err(),
            port.as_ref().err(),
            "aom_codec_dec_init"
        );
        let mut pair = Self {
            original: orig.ok()?,
            port: port.ok()?,
            count: DecodeCount::default(),
        };
        let controls = [
            (config.frame_size_limit != 0).then_some(Control::Uint(
                AOMD_SET_FRAME_SIZE_LIMIT as c_int,
                config.frame_size_limit,
            )),
            Some(Control::Int(
                AV1D_SET_OPERATING_POINT as c_int,
                config.operating_point,
            )),
            Some(Control::Int(
                AV1D_SET_OUTPUT_ALL_LAYERS as c_int,
                c_int::from(config.output_all_layers),
            )),
            Some(Control::Int(
                AV1D_SET_ROW_MT as c_int,
                c_int::from(config.row_mt),
            )),
            Some(Control::Int(
                AV1D_SET_SKIP_FILM_GRAIN as c_int,
                c_int::from(config.skip_film_grain),
            )),
        ];
        for control in controls.into_iter().flatten() {
            if pair.control(control).is_err() {
                return None;
            }
        }
        Some(pair)
    }

    pub fn control(&mut self, control: Control) -> Result<(), c_int> {
        let orig = self.original.control(control);
        let port = self.port.control(control);
        assert_eq!(orig, port, "decoder aom_codec_control({control:?})");
        orig
    }

    pub fn decode(&mut self, data: Option<&[u8]>) -> Result<Vec<DecodedFrame>, c_int> {
        let orig = self.original.decode(data);
        let port = self.port.decode(data);
        assert_eq!(orig.as_ref().err(), port.as_ref().err(), "aom_codec_decode");
        if orig.is_err() {
            self.count.errors += 1;
            assert_eq!(self.original.error(), self.port.error(), "decode error");
            assert_eq!(
                self.original.error_detail(),
                self.port.error_detail(),
                "decode detail"
            );
            return orig;
        }
        let (orig, port) = (orig.unwrap(), port.unwrap());
        assert_eq!(orig.len(), port.len(), "decoded frame count");
        for (index, (a, b)) in orig.iter().zip(&port).enumerate() {
            let head = |frame: &DecodedFrame| DecodedFrame {
                planes: Default::default(),
                ..frame.clone()
            };
            assert_eq!(head(a), head(b), "decoded frame {index} header");
            for (plane, (pa, pb)) in a.planes.iter().zip(&b.planes).enumerate() {
                let diff = pa.iter().zip(pb).position(|(x, y)| x != y);
                assert_eq!(
                    diff,
                    None,
                    "decoded frame {index} plane {plane} differs (lens {} and {})",
                    pa.len(),
                    pb.len()
                );
                assert_eq!(
                    pa.len(),
                    pb.len(),
                    "decoded frame {index} plane {plane} len"
                );
            }
            self.count.frames += 1;
        }
        if !orig.is_empty() {
            let orig_si = self.original.stream_info();
            let port_si = self.port.stream_info();
            assert_eq!(orig_si, port_si, "aom_codec_get_stream_info");
        }
        Ok(orig)
    }
}

/// Compares `aom_codec_peek_stream_info` on both sides.
pub fn compare_stream_info(data: &[u8]) -> bool {
    let orig = original::peek_stream_info(data);
    let port = port::peek_stream_info(data);
    assert_eq!(orig, port, "aom_codec_peek_stream_info");
    orig.is_ok()
}
