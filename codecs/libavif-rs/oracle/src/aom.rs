//! The original libaom and the port, with the same view of both.

use std::ffi::{c_char, c_int, c_uint, c_void, CStr, CString};
use std::mem::{self, MaybeUninit};
use std::ptr::{self, NonNull};
use std::slice;

use ::aom::types::{
    aom_codec_ctx_t, aom_codec_cx_pkt_t, aom_codec_dec_cfg_t, aom_codec_enc_cfg_t,
    aom_codec_flags_t, aom_codec_iter_t, aom_codec_stream_info_t, aom_image_t, aom_img_fmt_t,
    AOMD_SET_FRAME_SIZE_LIMIT, AOME_SET_CPUUSED, AOME_SET_CQ_LEVEL, AOME_SET_NUMBER_SPATIAL_LAYERS,
    AOME_SET_SHARPNESS, AOME_SET_SPATIAL_LAYER_ID, AOME_SET_TUNING, AOM_CODEC_CX_FRAME_PKT,
    AOM_CODEC_OK, AOM_CODEC_USE_HIGHBITDEPTH, AOM_IMG_FMT_HIGHBITDEPTH, AOM_IMG_FMT_I420,
    AOM_IMG_FMT_I422, AOM_IMG_FMT_I444, AV1D_SET_OPERATING_POINT, AV1D_SET_OUTPUT_ALL_LAYERS,
    AV1D_SET_ROW_MT, AV1D_SET_SKIP_FILM_GRAIN, AV1E_SET_AQ_MODE, AV1E_SET_CHROMA_SAMPLE_POSITION,
    AV1E_SET_COLOR_PRIMARIES, AV1E_SET_COLOR_RANGE, AV1E_SET_DELTAQ_MODE, AV1E_SET_ENABLE_CDEF,
    AV1E_SET_ENABLE_INTRABC, AV1E_SET_ENABLE_PALETTE, AV1E_SET_ENABLE_QM,
    AV1E_SET_ENABLE_RESTORATION, AV1E_SET_FILM_GRAIN_TEST_VECTOR, AV1E_SET_LOSSLESS,
    AV1E_SET_MATRIX_COEFFICIENTS, AV1E_SET_QM_MAX, AV1E_SET_ROW_MT,
    AV1E_SET_SKIP_POSTPROC_FILTERING, AV1E_SET_SUPERBLOCK_SIZE, AV1E_SET_TILE_COLUMNS,
    AV1E_SET_TILE_ROWS, AV1E_SET_TRANSFER_CHARACTERISTICS, AV1E_SET_TUNE_CONTENT,
};

use crate::Random;

/// Keeps `src/aom.c` (and its default scalar constructor when `ORACLE_AOM` is unset) linked into
/// every oracle test binary.
pub fn link() {
    original::link();
}

/// Checks that declarations, version strings, and error strings match the original C libaom.
pub fn check_declarations() {
    for (name, addr) in [
        "aom_codec_version",
        "aom_codec_av1_cx",
        "aom_codec_av1_dx",
        "aom_codec_encode",
    ]
    .into_iter()
    .zip(original::entry_points())
    {
        assert_ne!(addr, 0, "original {name} address is null");
    }

    assert_eq!(original::sizes(), port::sizes());
    assert_eq!(original::version(), ::aom::VERSION_CODE);
    assert_eq!(original::version_str(), ::aom::VERSION);
    for err in 0..=9 {
        assert_eq!(
            original::err_to_string(err),
            ::aom::status_message(err as u32),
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
            base | (AOM_IMG_FMT_HIGHBITDEPTH as u32)
        } else {
            base
        }
    }

    fn to_port(self) -> ::aom::PixelFormat {
        match self {
            Self::I420 => ::aom::PixelFormat::I420,
            Self::I422 => ::aom::PixelFormat::I422,
            Self::I444 => ::aom::PixelFormat::I444,
            Self::Mono => ::aom::PixelFormat::I400,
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

/// Properly aligned sample storage for [`FrameInput`].
#[derive(Clone, Debug)]
enum PlaneStorage {
    U8([Vec<u8>; 3]),
    /// High-bit-depth planes use `Vec<u16>` so plane pointers are always 2-byte aligned.
    U16([Vec<u16>; 3]),
}

/// A validated uncompressed YUV frame to pass to both encoders.
#[derive(Clone, Debug)]
pub struct FrameInput {
    width: u32,
    height: u32,
    depth: u32,
    format: PixelFormat,
    planes: PlaneStorage,
    /// Per-plane row stride in samples (bytes for 8-bit, `u16` elements for 10/12-bit).
    strides: [usize; 3],
}

impl FrameInput {
    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn depth(&self) -> u32 {
        self.depth
    }

    pub fn format(&self) -> PixelFormat {
        self.format
    }

    /// Validates dimensions, depth, strides, and plane lengths for an 8-bit frame.
    pub fn from_u8(
        width: u32,
        height: u32,
        format: PixelFormat,
        planes: [Vec<u8>; 3],
        strides: [usize; 3],
    ) -> Result<Self, &'static str> {
        let frame = Self {
            width,
            height,
            depth: 8,
            format,
            planes: PlaneStorage::U8(planes),
            strides,
        };
        frame.validate()?;
        Ok(frame)
    }

    /// Validates dimensions, depth, strides, and plane lengths for a 10- or 12-bit frame.
    pub fn from_u16(
        width: u32,
        height: u32,
        depth: u32,
        format: PixelFormat,
        planes: [Vec<u16>; 3],
        strides: [usize; 3],
    ) -> Result<Self, &'static str> {
        if !matches!(depth, 10 | 12) {
            return Err("high-bit-depth frame must be 10 or 12 bits");
        }
        let frame = Self {
            width,
            height,
            depth,
            format,
            planes: PlaneStorage::U16(planes),
            strides,
        };
        frame.validate()?;
        Ok(frame)
    }

    fn validate(&self) -> Result<(), &'static str> {
        if self.width == 0 || self.height == 0 {
            return Err("frame dimensions must be non-zero");
        }
        if !matches!(self.depth, 8 | 10 | 12) {
            return Err("unsupported bit depth");
        }
        let sample_bytes = if self.depth > 8 { 2usize } else { 1usize };
        let (shift_x, shift_y) = self.format.chroma_shift();
        let plane_count = if self.format == PixelFormat::Mono {
            1
        } else {
            3
        };
        for plane in 0..plane_count {
            let pw = if plane == 0 {
                self.width
            } else {
                (self.width + shift_x) >> shift_x
            } as usize;
            let ph = if plane == 0 {
                self.height
            } else {
                (self.height + shift_y) >> shift_y
            } as usize;
            let stride = self.strides[plane];
            if stride < pw {
                return Err("plane stride smaller than plane width");
            }
            let byte_stride = stride
                .checked_mul(sample_bytes)
                .ok_or("plane byte stride overflow")?;
            if byte_stride > i32::MAX as usize {
                return Err("plane byte stride exceeds i32::MAX");
            }
            let required = stride.checked_mul(ph).ok_or("plane size overflow")?;
            let actual = match &self.planes {
                PlaneStorage::U8(p) => {
                    if self.depth != 8 {
                        return Err("8-bit storage for high-bit-depth frame");
                    }
                    p[plane].len()
                }
                PlaneStorage::U16(p) => {
                    if self.depth <= 8 {
                        return Err("16-bit storage for 8-bit frame");
                    }
                    p[plane].len()
                }
            };
            if actual < required {
                return Err("plane buffer smaller than stride * height");
            }
        }
        Ok(())
    }

    /// Generates a deterministic gradient + noise frame, optionally with extra row stride padding.
    pub fn random(random: &mut Random, size: (u32, u32), depth: u32, format: PixelFormat) -> Self {
        let (width, height) = size;
        let max = (1u32 << depth) - 1;
        let (shift_x, shift_y) = format.chroma_shift();
        let plane_count = if format == PixelFormat::Mono { 1 } else { 3 };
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
        let mut strides = [0usize; 3];
        if depth > 8 {
            let mut planes = [Vec::new(), Vec::new(), Vec::new()];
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
                let stride = pw + pad_samples;
                let start = random.below(max + 1);
                let (dx, dy) = (random.below(9), random.below(9));
                let noise = random.pick(&[1, 1, 4, 60, max + 1]);
                let mut data = vec![0u16; ph * stride];
                for y in 0..ph {
                    let row = &mut data[y * stride..y * stride + pw];
                    for (x, slot) in row.iter_mut().enumerate() {
                        let sample =
                            (start + (x as u32) * dx + (y as u32) * dy + random.below(noise))
                                % (2 * max + 1);
                        *slot = sample.min(2 * max - sample) as u16;
                    }
                }
                planes[plane] = data;
                strides[plane] = stride;
            }
            Self::from_u16(width, height, depth, format, planes, strides).unwrap()
        } else {
            let mut planes = [Vec::new(), Vec::new(), Vec::new()];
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
                let stride = pw + pad_samples;
                let start = random.below(max + 1);
                let (dx, dy) = (random.below(9), random.below(9));
                let noise = random.pick(&[1, 1, 4, 60, max + 1]);
                let mut data = vec![0u8; ph * stride];
                for y in 0..ph {
                    let row = &mut data[y * stride..y * stride + pw];
                    for (x, slot) in row.iter_mut().enumerate() {
                        let sample =
                            (start + (x as u32) * dx + (y as u32) * dy + random.below(noise))
                                % (2 * max + 1);
                        *slot = sample.min(2 * max - sample) as u8;
                    }
                }
                planes[plane] = data;
                strides[plane] = stride;
            }
            Self::from_u8(width, height, format, planes, strides).unwrap()
        }
    }

    /// The PSNR in dB of the worst plane of `frame`, which must have the same size and format.
    pub fn psnr(&self, frame: &DecodedFrame) -> f64 {
        let max = f64::from((1u32 << self.depth) - 1);
        let (shift_x, _) = self.format.chroma_shift();
        let psnr = |index: usize| {
            let width = match index {
                0 => self.width,
                _ => self.width.div_ceil(1 << shift_x),
            };
            let (stride, width) = (self.strides[index], width as usize);
            let rows = |samples: Vec<u16>| -> Vec<u16> {
                let rows = samples.chunks(stride).map(|row| &row[..width]);
                rows.flatten().copied().collect()
            };
            let input = match &self.planes {
                PlaneStorage::U8(planes) => rows(planes[index].iter().map(|&v| v.into()).collect()),
                PlaneStorage::U16(planes) => rows(planes[index].clone()),
            };
            let decoded = &frame.planes[index];
            let decoded: Vec<u16> = if decoded.len() == input.len() {
                decoded.iter().map(|&v| v.into()).collect()
            } else {
                let (samples, _) = decoded.as_chunks::<2>();
                samples.iter().map(|&v| u16::from_ne_bytes(v)).collect()
            };
            assert_eq!(decoded.len(), input.len(), "samples of plane {index}");
            let squares = input.iter().zip(&decoded).map(|(&a, &b)| {
                let difference = f64::from(a) - f64::from(b);
                difference * difference
            });
            10.0 * (max * max * input.len() as f64 / squares.sum::<f64>()).log10()
        };
        let planes = if self.format == PixelFormat::Mono {
            1
        } else {
            3
        };
        (0..planes).map(psnr).fold(f64::INFINITY, f64::min)
    }

    /// Shifts each plane slightly to produce a related next frame in a sequence.
    pub fn perturb(&mut self, random: &mut Random) {
        let shift = random.below(5) as usize;
        match &mut self.planes {
            PlaneStorage::U8(planes) => {
                for (plane, &stride) in planes.iter_mut().zip(&self.strides) {
                    if plane.is_empty() || stride == 0 {
                        continue;
                    }
                    for row in plane.chunks_exact_mut(stride) {
                        let amount = shift.min(row.len());
                        row.rotate_right(amount);
                    }
                }
            }
            PlaneStorage::U16(planes) => {
                for (plane, &stride) in planes.iter_mut().zip(&self.strides) {
                    if plane.is_empty() || stride == 0 {
                        continue;
                    }
                    for row in plane.chunks_exact_mut(stride) {
                        let amount = shift.min(row.len());
                        row.rotate_right(amount);
                    }
                }
            }
        }
    }

    fn as_port_frame(&self) -> ::aom::Frame<'_> {
        let format = self.format.to_port();
        match &self.planes {
            PlaneStorage::U8(p) => ::aom::Frame::from_u8(
                self.width,
                self.height,
                format,
                [&p[0], &p[1], &p[2]],
                self.strides,
            )
            .expect("validated u8 frame"),
            PlaneStorage::U16(p) => ::aom::Frame::from_u16(
                self.width,
                self.height,
                format,
                [&p[0], &p[1], &p[2]],
                self.strides,
            )
            .expect("validated u16 frame"),
        }
    }

    /// Builds an `aom_image_t` borrowing `self.planes`. The returned image is only valid while
    /// `self` stays pinned in place and unmodified.
    fn as_aom_image(&self) -> aom_image_t {
        self.validate().expect("validated FrameInput invariant");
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
        match &self.planes {
            PlaneStorage::U8(planes) => {
                for plane in 0..plane_count {
                    image.planes[plane] = planes[plane].as_ptr().cast_mut();
                    image.stride[plane] = self.strides[plane] as i32;
                }
            }
            PlaneStorage::U16(planes) => {
                for plane in 0..plane_count {
                    image.planes[plane] = planes[plane].as_ptr().cast::<u8>().cast_mut();
                    image.stride[plane] = (self.strides[plane] * 2) as i32;
                }
            }
        }
        image
    }
}

/// Closed set of typed integer/unsigned encoder and decoder controls.
///
/// Restricting safe callers to this closed enum ensures pointer-valued C variadic controls cannot
/// be invoked with an integer argument across FFI.
#[derive(Clone, Copy, Debug)]
pub enum Control {
    CpuUsed(c_int),
    CqLevel(c_uint),
    Lossless(bool),
    TileRows(c_uint),
    TileColumns(c_uint),
    RowMt(bool),
    Tuning(c_int),
    SkipPostprocFiltering(bool),
    ColorPrimaries(c_int),
    TransferCharacteristics(c_int),
    MatrixCoefficients(c_int),
    ChromaSamplePosition(c_int),
    ColorRange(c_int),
    EnableQm(bool),
    QmMax(c_uint),
    EnableCdef(bool),
    EnableRestoration(bool),
    AqMode(c_uint),
    DeltaqMode(c_uint),
    Sharpness(c_uint),
    TuneContent(c_int),
    SuperblockSize(c_uint),
    EnablePalette(bool),
    EnableIntrabc(bool),
    FilmGrainTestVector(c_int),
    NumberSpatialLayers(c_int),
    SpatialLayerId(c_int),
    FrameSizeLimit(c_uint),
    OperatingPoint(c_int),
    OutputAllLayers(bool),
    DecoderRowMt(bool),
    SkipFilmGrain(bool),
    /// Fixed unregistered control ID (`999_999`) for verifying unknown-control rejection.
    UnknownControl(c_int),
}

#[derive(Clone, Copy, Debug)]
enum RawControl {
    Int(c_int, c_int),
    Uint(c_int, c_uint),
}

impl Control {
    fn to_raw(self) -> RawControl {
        match self {
            Self::CpuUsed(v) => RawControl::Int(AOME_SET_CPUUSED as c_int, v),
            Self::CqLevel(v) => RawControl::Uint(AOME_SET_CQ_LEVEL as c_int, v),
            Self::Lossless(v) => RawControl::Uint(AV1E_SET_LOSSLESS as c_int, c_uint::from(v)),
            Self::TileRows(v) => RawControl::Uint(AV1E_SET_TILE_ROWS as c_int, v),
            Self::TileColumns(v) => RawControl::Uint(AV1E_SET_TILE_COLUMNS as c_int, v),
            Self::RowMt(v) => RawControl::Uint(AV1E_SET_ROW_MT as c_int, c_uint::from(v)),
            Self::Tuning(v) => RawControl::Int(AOME_SET_TUNING as c_int, v),
            Self::SkipPostprocFiltering(v) => {
                RawControl::Uint(AV1E_SET_SKIP_POSTPROC_FILTERING as c_int, c_uint::from(v))
            }
            Self::ColorPrimaries(v) => RawControl::Int(AV1E_SET_COLOR_PRIMARIES as c_int, v),
            Self::TransferCharacteristics(v) => {
                RawControl::Int(AV1E_SET_TRANSFER_CHARACTERISTICS as c_int, v)
            }
            Self::MatrixCoefficients(v) => {
                RawControl::Int(AV1E_SET_MATRIX_COEFFICIENTS as c_int, v)
            }
            Self::ChromaSamplePosition(v) => {
                RawControl::Int(AV1E_SET_CHROMA_SAMPLE_POSITION as c_int, v)
            }
            Self::ColorRange(v) => RawControl::Int(AV1E_SET_COLOR_RANGE as c_int, v),
            Self::EnableQm(v) => RawControl::Uint(AV1E_SET_ENABLE_QM as c_int, c_uint::from(v)),
            Self::QmMax(v) => RawControl::Uint(AV1E_SET_QM_MAX as c_int, v),
            Self::EnableCdef(v) => RawControl::Uint(AV1E_SET_ENABLE_CDEF as c_int, c_uint::from(v)),
            Self::EnableRestoration(v) => {
                RawControl::Uint(AV1E_SET_ENABLE_RESTORATION as c_int, c_uint::from(v))
            }
            Self::AqMode(v) => RawControl::Uint(AV1E_SET_AQ_MODE as c_int, v),
            Self::DeltaqMode(v) => RawControl::Uint(AV1E_SET_DELTAQ_MODE as c_int, v),
            Self::Sharpness(v) => RawControl::Uint(AOME_SET_SHARPNESS as c_int, v),
            Self::TuneContent(v) => RawControl::Int(AV1E_SET_TUNE_CONTENT as c_int, v),
            Self::SuperblockSize(v) => RawControl::Uint(AV1E_SET_SUPERBLOCK_SIZE as c_int, v),
            Self::EnablePalette(v) => {
                RawControl::Int(AV1E_SET_ENABLE_PALETTE as c_int, c_int::from(v))
            }
            Self::EnableIntrabc(v) => {
                RawControl::Int(AV1E_SET_ENABLE_INTRABC as c_int, c_int::from(v))
            }
            Self::FilmGrainTestVector(v) => {
                RawControl::Int(AV1E_SET_FILM_GRAIN_TEST_VECTOR as c_int, v)
            }
            Self::NumberSpatialLayers(v) => {
                RawControl::Int(AOME_SET_NUMBER_SPATIAL_LAYERS as c_int, v)
            }
            Self::SpatialLayerId(v) => RawControl::Int(AOME_SET_SPATIAL_LAYER_ID as c_int, v),
            Self::FrameSizeLimit(v) => RawControl::Uint(AOMD_SET_FRAME_SIZE_LIMIT as c_int, v),
            Self::OperatingPoint(v) => RawControl::Int(AV1D_SET_OPERATING_POINT as c_int, v),
            Self::OutputAllLayers(v) => {
                RawControl::Int(AV1D_SET_OUTPUT_ALL_LAYERS as c_int, c_int::from(v))
            }
            Self::DecoderRowMt(v) => RawControl::Uint(AV1D_SET_ROW_MT as c_int, c_uint::from(v)),
            Self::SkipFilmGrain(v) => {
                RawControl::Int(AV1D_SET_SKIP_FILM_GRAIN as c_int, c_int::from(v))
            }
            Self::UnknownControl(v) => RawControl::Int(999_999, v),
        }
    }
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
    pub fn apply(&self, cfg: &mut ::aom::EncodeConfig) {
        let end_usage = match self.end_usage {
            x if x == ::aom::RateControlMode::Vbr as u32 => ::aom::RateControlMode::Vbr,
            x if x == ::aom::RateControlMode::Cbr as u32 => ::aom::RateControlMode::Cbr,
            x if x == ::aom::RateControlMode::Cq as u32 => ::aom::RateControlMode::Cq,
            _ => ::aom::RateControlMode::Q,
        };
        cfg.set_size(self.width, self.height)
            .set_profile(self.format.profile(self.depth))
            .set_bit_depth(self.depth)
            .set_monochrome(self.format == PixelFormat::Mono)
            .set_threads(self.threads)
            .set_end_usage(end_usage)
            .set_target_bitrate(self.target_bitrate)
            .set_quantizer_range(self.min_quantizer, self.max_quantizer)
            .set_lag_in_frames(self.lag_in_frames)
            .set_limit(self.limit)
            .set_kf_max_dist(self.kf_max_dist)
            .set_use_fixed_qp_offsets(self.use_fixed_qp_offsets);
    }

    pub fn high_bit_depth(&self) -> bool {
        self.depth > 8
    }
}

/// One packet returned by `aom_codec_get_cx_data`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Packet {
    pub kind: c_int,
    pub pts: i64,
    pub duration: u64,
    pub flags: u32,
    pub partition_id: i32,
    pub vis_frame_size: usize,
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

/// Extracts tight plane bytes from a decoded `aom_image_t` view, verifying plane pointer and
/// stride consistency.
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
    let highbd = fmt & (AOM_IMG_FMT_HIGHBITDEPTH as u32) != 0;
    let sample_bytes = if highbd { 2usize } else { 1usize };
    let mut index = 0usize;
    planes.map(|ptr| {
        let plane = index;
        index += 1;
        if plane > 0 && monochrome {
            return Vec::new();
        }
        assert!(
            !ptr.is_null(),
            "decoded plane {plane} pointer is null (monochrome={monochrome})"
        );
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
        let row_bytes = width * sample_bytes;
        assert!(
            strides[plane] >= 0 && (strides[plane] as usize) >= row_bytes,
            "decoded plane {plane} stride {} smaller than row bytes {row_bytes}",
            strides[plane]
        );
        if highbd {
            assert_eq!(
                strides[plane] as usize % 2,
                0,
                "high-bit-depth plane {plane} stride {} is odd",
                strides[plane]
            );
            assert_eq!(
                (ptr as usize) % 2,
                0,
                "high-bit-depth plane {plane} pointer is misaligned"
            );
        }
        let stride = strides[plane] as isize;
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

/// Ensures raw pointer fields inside `aom_codec_enc_cfg_t` cannot cross safe FFI as dangling
/// buffers.
fn assert_no_raw_stats_buffers(cfg: &aom_codec_enc_cfg_t) {
    assert!(
        cfg.rc_twopass_stats_in.buf.is_null() && cfg.rc_twopass_stats_in.sz == 0,
        "safe enc_cfg FFI requires null rc_twopass_stats_in"
    );
    assert!(
        cfg.rc_firstpass_mb_stats_in.buf.is_null() && cfg.rc_firstpass_mb_stats_in.sz == 0,
        "safe enc_cfg FFI requires null rc_firstpass_mb_stats_in"
    );
}

/// Compares every field of `aom_codec_enc_cfg_t` (including nested `cfg_options_t`) without
/// reading struct padding bytes.
fn assert_enc_cfg_eq(orig: &aom_codec_enc_cfg_t, port: &aom_codec_enc_cfg_t) {
    assert_eq!(orig.g_usage, port.g_usage, "g_usage");
    assert_eq!(orig.g_threads, port.g_threads, "g_threads");
    assert_eq!(orig.g_profile, port.g_profile, "g_profile");
    assert_eq!(orig.g_w, port.g_w, "g_w");
    assert_eq!(orig.g_h, port.g_h, "g_h");
    assert_eq!(orig.g_limit, port.g_limit, "g_limit");
    assert_eq!(
        orig.g_forced_max_frame_width, port.g_forced_max_frame_width,
        "g_forced_max_frame_width"
    );
    assert_eq!(
        orig.g_forced_max_frame_height, port.g_forced_max_frame_height,
        "g_forced_max_frame_height"
    );
    assert_eq!(orig.g_bit_depth, port.g_bit_depth, "g_bit_depth");
    assert_eq!(
        orig.g_input_bit_depth, port.g_input_bit_depth,
        "g_input_bit_depth"
    );
    assert_eq!(orig.g_timebase.num, port.g_timebase.num, "g_timebase.num");
    assert_eq!(orig.g_timebase.den, port.g_timebase.den, "g_timebase.den");
    assert_eq!(
        orig.g_error_resilient, port.g_error_resilient,
        "g_error_resilient"
    );
    assert_eq!(orig.g_pass, port.g_pass, "g_pass");
    assert_eq!(
        orig.g_lag_in_frames, port.g_lag_in_frames,
        "g_lag_in_frames"
    );
    assert_eq!(
        orig.rc_dropframe_thresh, port.rc_dropframe_thresh,
        "rc_dropframe_thresh"
    );
    assert_eq!(orig.rc_resize_mode, port.rc_resize_mode, "rc_resize_mode");
    assert_eq!(
        orig.rc_resize_denominator, port.rc_resize_denominator,
        "rc_resize_denominator"
    );
    assert_eq!(
        orig.rc_resize_kf_denominator, port.rc_resize_kf_denominator,
        "rc_resize_kf_denominator"
    );
    assert_eq!(
        orig.rc_superres_mode, port.rc_superres_mode,
        "rc_superres_mode"
    );
    assert_eq!(
        orig.rc_superres_denominator, port.rc_superres_denominator,
        "rc_superres_denominator"
    );
    assert_eq!(
        orig.rc_superres_kf_denominator, port.rc_superres_kf_denominator,
        "rc_superres_kf_denominator"
    );
    assert_eq!(
        orig.rc_superres_qthresh, port.rc_superres_qthresh,
        "rc_superres_qthresh"
    );
    assert_eq!(
        orig.rc_superres_kf_qthresh, port.rc_superres_kf_qthresh,
        "rc_superres_kf_qthresh"
    );
    assert_eq!(orig.rc_end_usage, port.rc_end_usage, "rc_end_usage");
    assert_eq!(
        orig.rc_twopass_stats_in.buf.is_null(),
        port.rc_twopass_stats_in.buf.is_null(),
        "rc_twopass_stats_in.buf"
    );
    assert_eq!(
        orig.rc_twopass_stats_in.sz, port.rc_twopass_stats_in.sz,
        "rc_twopass_stats_in.sz"
    );
    assert_eq!(
        orig.rc_firstpass_mb_stats_in.buf.is_null(),
        port.rc_firstpass_mb_stats_in.buf.is_null(),
        "rc_firstpass_mb_stats_in.buf"
    );
    assert_eq!(
        orig.rc_firstpass_mb_stats_in.sz, port.rc_firstpass_mb_stats_in.sz,
        "rc_firstpass_mb_stats_in.sz"
    );
    assert_eq!(
        orig.rc_target_bitrate, port.rc_target_bitrate,
        "rc_target_bitrate"
    );
    assert_eq!(
        orig.rc_min_quantizer, port.rc_min_quantizer,
        "rc_min_quantizer"
    );
    assert_eq!(
        orig.rc_max_quantizer, port.rc_max_quantizer,
        "rc_max_quantizer"
    );
    assert_eq!(
        orig.rc_undershoot_pct, port.rc_undershoot_pct,
        "rc_undershoot_pct"
    );
    assert_eq!(
        orig.rc_overshoot_pct, port.rc_overshoot_pct,
        "rc_overshoot_pct"
    );
    assert_eq!(orig.rc_buf_sz, port.rc_buf_sz, "rc_buf_sz");
    assert_eq!(
        orig.rc_buf_initial_sz, port.rc_buf_initial_sz,
        "rc_buf_initial_sz"
    );
    assert_eq!(
        orig.rc_buf_optimal_sz, port.rc_buf_optimal_sz,
        "rc_buf_optimal_sz"
    );
    assert_eq!(
        orig.rc_2pass_vbr_bias_pct, port.rc_2pass_vbr_bias_pct,
        "rc_2pass_vbr_bias_pct"
    );
    assert_eq!(
        orig.rc_2pass_vbr_minsection_pct, port.rc_2pass_vbr_minsection_pct,
        "rc_2pass_vbr_minsection_pct"
    );
    assert_eq!(
        orig.rc_2pass_vbr_maxsection_pct, port.rc_2pass_vbr_maxsection_pct,
        "rc_2pass_vbr_maxsection_pct"
    );
    assert_eq!(orig.fwd_kf_enabled, port.fwd_kf_enabled, "fwd_kf_enabled");
    assert_eq!(orig.kf_mode, port.kf_mode, "kf_mode");
    assert_eq!(orig.kf_min_dist, port.kf_min_dist, "kf_min_dist");
    assert_eq!(orig.kf_max_dist, port.kf_max_dist, "kf_max_dist");
    assert_eq!(orig.sframe_dist, port.sframe_dist, "sframe_dist");
    assert_eq!(orig.sframe_mode, port.sframe_mode, "sframe_mode");
    assert_eq!(
        orig.large_scale_tile, port.large_scale_tile,
        "large_scale_tile"
    );
    assert_eq!(orig.monochrome, port.monochrome, "monochrome");
    assert_eq!(
        orig.full_still_picture_hdr, port.full_still_picture_hdr,
        "full_still_picture_hdr"
    );
    assert_eq!(orig.save_as_annexb, port.save_as_annexb, "save_as_annexb");
    assert_eq!(
        orig.tile_width_count, port.tile_width_count,
        "tile_width_count"
    );
    assert_eq!(
        orig.tile_height_count, port.tile_height_count,
        "tile_height_count"
    );
    assert_eq!(orig.tile_widths, port.tile_widths, "tile_widths");
    assert_eq!(orig.tile_heights, port.tile_heights, "tile_heights");
    assert_eq!(
        orig.use_fixed_qp_offsets, port.use_fixed_qp_offsets,
        "use_fixed_qp_offsets"
    );
    assert_eq!(
        orig.fixed_qp_offsets, port.fixed_qp_offsets,
        "fixed_qp_offsets"
    );

    let (eo, ep) = (&orig.encoder_cfg, &port.encoder_cfg);
    assert_eq!(eo.init_by_cfg_file, ep.init_by_cfg_file);
    assert_eq!(eo.super_block_size, ep.super_block_size);
    assert_eq!(eo.max_partition_size, ep.max_partition_size);
    assert_eq!(eo.min_partition_size, ep.min_partition_size);
    assert_eq!(eo.disable_ab_partition_type, ep.disable_ab_partition_type);
    assert_eq!(
        eo.disable_rect_partition_type,
        ep.disable_rect_partition_type
    );
    assert_eq!(
        eo.disable_1to4_partition_type,
        ep.disable_1to4_partition_type
    );
    assert_eq!(eo.disable_flip_idtx, ep.disable_flip_idtx);
    assert_eq!(eo.disable_cdef, ep.disable_cdef);
    assert_eq!(eo.disable_lr, ep.disable_lr);
    assert_eq!(eo.disable_obmc, ep.disable_obmc);
    assert_eq!(eo.disable_warp_motion, ep.disable_warp_motion);
    assert_eq!(eo.disable_global_motion, ep.disable_global_motion);
    assert_eq!(eo.disable_dist_wtd_comp, ep.disable_dist_wtd_comp);
    assert_eq!(eo.disable_diff_wtd_comp, ep.disable_diff_wtd_comp);
    assert_eq!(eo.disable_inter_intra_comp, ep.disable_inter_intra_comp);
    assert_eq!(eo.disable_masked_comp, ep.disable_masked_comp);
    assert_eq!(eo.disable_one_sided_comp, ep.disable_one_sided_comp);
    assert_eq!(eo.disable_palette, ep.disable_palette);
    assert_eq!(eo.disable_intrabc, ep.disable_intrabc);
    assert_eq!(eo.disable_cfl, ep.disable_cfl);
    assert_eq!(eo.disable_smooth_intra, ep.disable_smooth_intra);
    assert_eq!(eo.disable_filter_intra, ep.disable_filter_intra);
    assert_eq!(eo.disable_dual_filter, ep.disable_dual_filter);
    assert_eq!(eo.disable_intra_angle_delta, ep.disable_intra_angle_delta);
    assert_eq!(eo.disable_intra_edge_filter, ep.disable_intra_edge_filter);
    assert_eq!(eo.disable_tx_64x64, ep.disable_tx_64x64);
    assert_eq!(eo.disable_smooth_inter_intra, ep.disable_smooth_inter_intra);
    assert_eq!(eo.disable_inter_inter_wedge, ep.disable_inter_inter_wedge);
    assert_eq!(eo.disable_inter_intra_wedge, ep.disable_inter_intra_wedge);
    assert_eq!(eo.disable_paeth_intra, ep.disable_paeth_intra);
    assert_eq!(eo.disable_trellis_quant, ep.disable_trellis_quant);
    assert_eq!(eo.disable_ref_frame_mv, ep.disable_ref_frame_mv);
    assert_eq!(eo.reduced_reference_set, ep.reduced_reference_set);
    assert_eq!(eo.reduced_tx_type_set, ep.reduced_tx_type_set);
}

mod original {
    use super::*;

    #[repr(C)]
    struct OracleAomPacket {
        kind: c_int,
        pts: i64,
        duration: u64,
        flags: u32,
        partition_id: c_int,
        vis_frame_size: usize,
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
        fn oracle_aom_entry_points(out: *mut usize);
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

    pub fn entry_points() -> [usize; 4] {
        let mut out = [0; 4];
        // SAFETY: writes 4 `usize` function-pointer addresses.
        unsafe { oracle_aom_entry_points(out.as_mut_ptr()) };
        out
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
            assert_no_raw_stats_buffers(cfg);
            let mut err = 0;
            // SAFETY: `cfg` (with null stats buffers) and `err` are valid.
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
            assert_no_raw_stats_buffers(cfg);
            // SAFETY: context and config (with null stats buffers) are valid.
            let err = unsafe { oracle_aom_enc_config_set(self.0.as_ptr(), cfg) };
            if err == AOM_CODEC_OK as c_int {
                Ok(())
            } else {
                Err(err)
            }
        }

        pub fn control(&mut self, control: Control) -> Result<(), c_int> {
            // SAFETY: `Control` is a closed enum whose variants match the C variadic parameter
            // types declared in `aomcx.h`/`aomdx.h`.
            let err = unsafe {
                match control.to_raw() {
                    RawControl::Int(id, value) => {
                        oracle_aom_control_int(self.0.as_ptr(), id, value)
                    }
                    RawControl::Uint(id, value) => {
                        oracle_aom_control_uint(self.0.as_ptr(), id, value)
                    }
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
            // SAFETY: context and validated `img_ptr` (borrowing `frame`) are valid for the call.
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
                    partition_id: pkt.partition_id,
                    vis_frame_size: pkt.vis_frame_size,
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

/// The port alone, for input with which the original reads outside its buffers.
pub use port::Encoder as PortEncoder;

mod port {
    use super::*;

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

    pub fn enc_config_default(usage: u32) -> Result<::aom::EncodeConfig, c_int> {
        ::aom::EncodeConfig::default_for_raw_usage(usage).map_err(|err| err.code().raw() as c_int)
    }

    pub fn peek_stream_info(data: &[u8]) -> Result<StreamInfo, c_int> {
        match ::aom::peek_stream_info(data) {
            Ok(si) => Ok(StreamInfo {
                w: si.width,
                h: si.height,
                is_kf: u32::from(si.is_keyframe),
                number_spatial_layers: si.number_spatial_layers,
                number_temporal_layers: si.number_temporal_layers,
                is_annexb: u32::from(si.is_annexb),
            }),
            Err(err) => Err(err.code().raw() as c_int),
        }
    }

    pub struct Encoder {
        inner: ::aom::Encoder,
        last_error: Option<::aom::Error>,
    }

    impl Encoder {
        pub fn open(cfg: &::aom::EncodeConfig, high_bit_depth: bool) -> Result<Self, c_int> {
            ::aom::Encoder::open_with_high_bit_depth(cfg, high_bit_depth)
                .map(|inner| Self {
                    inner,
                    last_error: None,
                })
                .map_err(|err| err.code().raw() as c_int)
        }

        fn record(&mut self, result: Result<(), ::aom::Error>) -> Result<(), c_int> {
            match result {
                Ok(()) => {
                    self.last_error = None;
                    Ok(())
                }
                Err(err) => {
                    let code = err.code().raw() as c_int;
                    self.last_error = Some(err);
                    Err(code)
                }
            }
        }

        pub fn set_config(&mut self, cfg: &::aom::EncodeConfig) -> Result<(), c_int> {
            let res = self.inner.set_config(cfg);
            self.record(res)
        }

        pub fn control(&mut self, control: Control) -> Result<(), c_int> {
            let res = match control {
                Control::CpuUsed(v) => self.inner.set_control(::aom::EncoderControl::CpuUsed(v)),
                Control::CqLevel(v) => self.inner.set_control(::aom::EncoderControl::CqLevel(v)),
                Control::Lossless(v) => self.inner.set_control(::aom::EncoderControl::Lossless(v)),
                Control::TileRows(v) => self.inner.set_control(::aom::EncoderControl::TileRows(v)),
                Control::TileColumns(v) => self
                    .inner
                    .set_control(::aom::EncoderControl::TileColumns(v)),
                Control::RowMt(v) => self.inner.set_control(::aom::EncoderControl::RowMt(v)),
                Control::Tuning(v) => self.inner.set_raw_tuning(v),
                Control::SkipPostprocFiltering(v) => self
                    .inner
                    .set_control(::aom::EncoderControl::SkipPostprocFiltering(v)),
                Control::ColorPrimaries(v) => self
                    .inner
                    .set_control(::aom::EncoderControl::ColorPrimaries(v)),
                Control::TransferCharacteristics(v) => self
                    .inner
                    .set_control(::aom::EncoderControl::TransferCharacteristics(v)),
                Control::MatrixCoefficients(v) => self
                    .inner
                    .set_control(::aom::EncoderControl::MatrixCoefficients(v)),
                Control::ChromaSamplePosition(v) => self
                    .inner
                    .set_control(::aom::EncoderControl::ChromaSamplePosition(v)),
                Control::ColorRange(v) => self.inner.set_control(
                    ::aom::EncoderControl::ColorRange(if v == ::aom::ColorRange::Studio as c_int {
                        ::aom::ColorRange::Studio
                    } else {
                        ::aom::ColorRange::Full
                    }),
                ),
                Control::EnableQm(v) => self.inner.set_control(::aom::EncoderControl::EnableQm(v)),
                Control::QmMax(v) => self.inner.set_control(::aom::EncoderControl::QmMax(v)),
                Control::EnableCdef(v) => {
                    self.inner.set_control(::aom::EncoderControl::EnableCdef(v))
                }
                Control::EnableRestoration(v) => self
                    .inner
                    .set_control(::aom::EncoderControl::EnableRestoration(v)),
                Control::AqMode(v) => self.inner.set_control(::aom::EncoderControl::AqMode(v)),
                Control::DeltaqMode(v) => {
                    self.inner.set_control(::aom::EncoderControl::DeltaqMode(v))
                }
                Control::Sharpness(v) => {
                    self.inner.set_control(::aom::EncoderControl::Sharpness(v))
                }
                Control::TuneContent(v) => self
                    .inner
                    .set_control(::aom::EncoderControl::TuneContent(v)),
                Control::SuperblockSize(v) => {
                    let sb = match v {
                        x if x == ::aom::SuperblockSize::Size64x64 as u32 => {
                            ::aom::SuperblockSize::Size64x64
                        }
                        x if x == ::aom::SuperblockSize::Size128x128 as u32 => {
                            ::aom::SuperblockSize::Size128x128
                        }
                        _ => ::aom::SuperblockSize::Dynamic,
                    };
                    self.inner
                        .set_control(::aom::EncoderControl::SuperblockSize(sb))
                }
                Control::EnablePalette(v) => self
                    .inner
                    .set_control(::aom::EncoderControl::EnablePalette(v)),
                Control::EnableIntrabc(v) => self
                    .inner
                    .set_control(::aom::EncoderControl::EnableIntrabc(v)),
                Control::FilmGrainTestVector(v) => self
                    .inner
                    .set_control(::aom::EncoderControl::FilmGrainTestVector(v)),
                Control::NumberSpatialLayers(v) => self
                    .inner
                    .set_control(::aom::EncoderControl::NumberSpatialLayers(v)),
                Control::SpatialLayerId(v) => self
                    .inner
                    .set_control(::aom::EncoderControl::SpatialLayerId(v)),
                Control::UnknownControl(v) => self.inner.set_unknown_control(v),
                _ => panic!("decoder control passed to encoder: {control:?}"),
            };
            self.record(res)
        }

        pub fn set_option(&mut self, name: &CStr, value: &CStr) -> Result<(), c_int> {
            let res = self.inner.set_option_cstr(name, value);
            self.record(res)
        }

        pub fn encode(
            &mut self,
            frame: Option<&FrameInput>,
            pts: i64,
            duration: u64,
            flags: u32,
        ) -> Result<Vec<Packet>, c_int> {
            let enc_flags = ::aom::EncodeFlags::from_bits(flags);
            let res = match frame {
                Some(input) => {
                    let port_frame = input.as_port_frame();
                    self.inner
                        .encode(&port_frame, pts, duration as u32, enc_flags)
                }
                None => self.inner.flush(pts, duration as u32, enc_flags),
            };
            let mut pkt_iter = match res {
                Ok(iter) => {
                    self.last_error = None;
                    iter
                }
                Err(err) => {
                    let code = err.code().raw() as c_int;
                    self.last_error = Some(err);
                    return Err(code);
                }
            };
            let mut packets = Vec::new();
            while let Some(pkt) = pkt_iter.next_packet() {
                match pkt {
                    ::aom::Packet::Frame(frame) => packets.push(Packet {
                        kind: AOM_CODEC_CX_FRAME_PKT as c_int,
                        pts: frame.pts,
                        duration: frame.duration,
                        flags: frame.flags.bits(),
                        partition_id: frame.partition_id,
                        vis_frame_size: frame.vis_frame_size,
                        data: frame.data.to_vec(),
                    }),
                    ::aom::Packet::Other { kind } => packets.push(Packet {
                        kind: kind as c_int,
                        pts: 0,
                        duration: 0,
                        flags: 0,
                        partition_id: 0,
                        vis_frame_size: 0,
                        data: Vec::new(),
                    }),
                    _ => unreachable!(),
                }
            }
            Ok(packets)
        }

        pub fn error(&self) -> String {
            self.last_error
                .as_ref()
                .map_or_else(|| "Success".to_owned(), |e| e.message().to_owned())
        }

        pub fn error_detail(&self) -> Option<String> {
            self.last_error
                .as_ref()
                .and_then(|e| e.detail().map(ToOwned::to_owned))
        }
    }

    pub struct Decoder {
        inner: ::aom::Decoder,
        last_error: Option<::aom::Error>,
    }

    impl Decoder {
        pub fn open(config: &DecodeConfig) -> Result<Self, c_int> {
            ::aom::Decoder::open(::aom::DecodeConfig {
                threads: config.threads,
                allow_lowbitdepth: config.allow_lowbitdepth != 0,
            })
            .map(|inner| Self {
                inner,
                last_error: None,
            })
            .map_err(|err| err.code().raw() as c_int)
        }

        fn record(&mut self, result: Result<(), ::aom::Error>) -> Result<(), c_int> {
            match result {
                Ok(()) => {
                    self.last_error = None;
                    Ok(())
                }
                Err(err) => {
                    let code = err.code().raw() as c_int;
                    self.last_error = Some(err);
                    Err(code)
                }
            }
        }

        pub fn control(&mut self, control: Control) -> Result<(), c_int> {
            let res = match control {
                Control::FrameSizeLimit(v) => self
                    .inner
                    .set_control(::aom::DecoderControl::FrameSizeLimit(v)),
                Control::OperatingPoint(v) => self
                    .inner
                    .set_control(::aom::DecoderControl::OperatingPoint(v)),
                Control::OutputAllLayers(v) => self
                    .inner
                    .set_control(::aom::DecoderControl::OutputAllLayers(v)),
                Control::DecoderRowMt(v) => self.inner.set_control(::aom::DecoderControl::RowMt(v)),
                Control::SkipFilmGrain(v) => self
                    .inner
                    .set_control(::aom::DecoderControl::SkipFilmGrain(v)),
                Control::UnknownControl(v) => self.inner.set_unknown_control(v),
                _ => panic!("encoder control passed to decoder: {control:?}"),
            };
            self.record(res)
        }

        pub fn decode(&mut self, data: Option<&[u8]>) -> Result<Vec<DecodedFrame>, c_int> {
            let res = match data {
                Some(bytes) => self.inner.decode(bytes),
                None => self.inner.flush(),
            };
            self.record(res)?;
            let mut frames = Vec::new();
            loop {
                let pic = match self.inner.next_picture() {
                    Ok(Some(pic)) => pic,
                    Ok(None) => break,
                    Err(err) => {
                        let code = err.code().raw() as c_int;
                        self.last_error = Some(err);
                        return Err(code);
                    }
                };
                let size = (pic.width(), pic.height());
                let monochrome = pic.monochrome();
                let chroma_shift = pic.chroma_shift();
                let color = pic.color();
                let mut metadata = Vec::with_capacity(pic.metadata_count());
                for index in 0..pic.metadata_count() {
                    if let Some(meta) = pic.metadata(index) {
                        metadata.push((meta.kind, meta.payload.to_vec()));
                    }
                }
                let mut planes: [Vec<u8>; 3] = Default::default();
                for (plane_idx, slot) in planes.iter_mut().enumerate() {
                    if plane_idx > 0 && monochrome {
                        continue;
                    }
                    let plane = pic.plane(plane_idx).expect("decoded plane present");
                    let mut out =
                        Vec::with_capacity(plane.height() * plane.width() * plane.sample_bytes());
                    for y in 0..plane.height() {
                        out.extend_from_slice(plane.row(y));
                    }
                    *slot = out;
                }
                frames.push(DecodedFrame {
                    fmt: pic.raw_format(),
                    size,
                    depth: pic.bit_depth(),
                    monochrome,
                    chroma_shift,
                    color: (
                        u32::from(color.primaries),
                        u32::from(color.transfer),
                        u32::from(color.matrix),
                        color.range as u32,
                        color.chroma_sample_position,
                    ),
                    spatial_id: pic.spatial_id(),
                    temporal_id: pic.temporal_id(),
                    metadata,
                    planes,
                });
            }
            Ok(frames)
        }

        pub fn stream_info(&mut self) -> Result<StreamInfo, c_int> {
            match self.inner.stream_info() {
                Ok(si) => {
                    self.last_error = None;
                    Ok(StreamInfo {
                        w: si.width,
                        h: si.height,
                        is_kf: u32::from(si.is_keyframe),
                        number_spatial_layers: si.number_spatial_layers,
                        number_temporal_layers: si.number_temporal_layers,
                        is_annexb: u32::from(si.is_annexb),
                    })
                }
                Err(err) => {
                    let code = err.code().raw() as c_int;
                    self.last_error = Some(err);
                    Err(code)
                }
            }
        }

        pub fn error(&self) -> String {
            self.last_error
                .as_ref()
                .map_or_else(|| "Success".to_owned(), |e| e.message().to_owned())
        }

        pub fn error_detail(&self) -> Option<String> {
            self.last_error
                .as_ref()
                .and_then(|e| e.detail().map(ToOwned::to_owned))
        }
    }
}

/// Returns the default encoder configuration from both sides after asserting every field is
/// identical.
pub fn default_enc_config(usage: u32) -> Result<::aom::EncodeConfig, c_int> {
    let orig = original::enc_config_default(usage);
    let port = port::enc_config_default(usage);
    assert_eq!(
        orig.as_ref().err(),
        port.as_ref().err(),
        "enc_config_default({usage})"
    );
    let (orig, port) = (orig?, port?);
    assert_enc_cfg_eq(&orig, port.as_raw());
    Ok(port)
}

/// Encodes with both the original C libaom and the Rust port side by side.
pub struct EncoderPair {
    original: original::Context,
    port: port::Encoder,
}

impl EncoderPair {
    /// Opens both encoders from `EncodeConfig`. Returns `Err(code)` if both refuse the config.
    pub fn open(config: &EncodeConfig) -> Result<Self, c_int> {
        let mut cfg = default_enc_config(config.usage)?;
        config.apply(&mut cfg);
        Self::open_config(&cfg, config.high_bit_depth())
    }

    /// Opens both encoders from a `::aom::EncodeConfig`.
    pub fn open_config(cfg: &::aom::EncodeConfig, high_bit_depth: bool) -> Result<Self, c_int> {
        let flags = if high_bit_depth {
            AOM_CODEC_USE_HIGHBITDEPTH as aom_codec_flags_t
        } else {
            0
        };
        let orig = original::Context::open_encoder(cfg.as_raw(), flags);
        let port = port::Encoder::open(cfg, high_bit_depth);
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

    pub fn set_config(&mut self, cfg: &::aom::EncodeConfig) -> Result<(), c_int> {
        let orig = self.original.set_config(cfg.as_raw());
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
        self.set_options(name, value, value)
    }

    /// Sets an option to another value in the port. This is for a value with which the original
    /// writes outside its buffers, but which means the same as one with which it does not.
    pub fn set_options(
        &mut self,
        name: &str,
        original_value: &str,
        port_value: &str,
    ) -> Result<(), c_int> {
        let name_c = CString::new(name).unwrap();
        let [orig_c, port_c] = [original_value, port_value].map(|v| CString::new(v).unwrap());
        let orig = self.original.set_option(&name_c, &orig_c);
        let port = self.port.set_option(&name_c, &port_c);
        assert_eq!(
            orig, port,
            "aom_codec_set_option({name:?}, {original_value:?}, {port_value:?})"
        );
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
                (
                    a.kind,
                    a.pts,
                    a.duration,
                    a.flags,
                    a.partition_id,
                    a.vis_frame_size
                ),
                (
                    b.kind,
                    b.pts,
                    b.duration,
                    b.flags,
                    b.partition_id,
                    b.vis_frame_size
                ),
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
    port: port::Decoder,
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
        let port = port::Decoder::open(config);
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
            (config.frame_size_limit != 0)
                .then_some(Control::FrameSizeLimit(config.frame_size_limit)),
            Some(Control::OperatingPoint(config.operating_point)),
            Some(Control::OutputAllLayers(config.output_all_layers)),
            Some(Control::DecoderRowMt(config.row_mt)),
            Some(Control::SkipFilmGrain(config.skip_film_grain)),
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
