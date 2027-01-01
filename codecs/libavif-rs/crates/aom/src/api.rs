//! Safe Rust interface to the owned libaom 3.15.2 AV1 codec.

#![forbid(unsafe_code)]
#![warn(missing_docs, clippy::all)]

#[cfg(feature = "encode")]
use core::ffi::CStr;
use core::fmt;
#[cfg(any(feature = "encode", feature = "decode"))]
use core::marker::PhantomData;
#[cfg(feature = "encode")]
use core::ops::{BitOr, BitOrAssign};
#[cfg(feature = "decode")]
use core::ptr::NonNull;
#[cfg(feature = "encode")]
use std::ffi::CString;

#[cfg(any(feature = "encode", feature = "decode"))]
use crate::aom::aom_codec::CodecContext;
use crate::aom::aom_codec::{err_code_to_str, VERSION_PACKED, VERSION_STR};
#[cfg(feature = "decode")]
use crate::aom::aom_decoder::{
    dec_decode, dec_next_picture, dec_open, dec_peek_stream_info, dec_qmatrix_levels,
    dec_stream_info,
};
#[cfg(feature = "encode")]
use crate::aom::aom_encoder::{
    enc_config_default, enc_encode, enc_next_packet, enc_open, enc_set_config, RawEncCfg,
};
#[cfg(feature = "encode")]
use crate::aom::aom_image::build_frame_image;
#[cfg(any(feature = "encode", feature = "decode"))]
use crate::aom::aom_image::image_samples;
#[cfg(feature = "decode")]
pub use crate::aom::aom_image::DecodedPlane;
#[cfg(feature = "encode")]
pub use crate::aom::aom_image::PlaneRef;
#[cfg(feature = "decode")]
use crate::aom::aom_image::{picture_metadata, picture_metadata_count};
use crate::types::*;

/// Version string of the ported libaom release.
pub const VERSION: &str = VERSION_STR;

/// Packed `(major << 16) | (minor << 8) | patch` version number.
pub const VERSION_CODE: i32 = VERSION_PACKED;

/// Build configuration string matching the upstream libaom configuration.
pub const BUILD_CONFIG: &str = crate::generated::config::aom_config::BUILD_CONFIG;

/// Returns libaom's error message for a raw status code.
pub const fn status_message(code: u32) -> &'static str {
    err_code_to_str(code)
}

/// Error codes reported by the AV1 encoder and decoder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
#[non_exhaustive]
pub enum ErrorCode {
    /// Unspecified internal error.
    Unspecified = AOM_CODEC_ERROR,
    /// Memory allocation failure.
    OutOfMemory = AOM_CODEC_MEM_ERROR,
    /// Codec ABI version mismatch.
    AbiMismatch = AOM_CODEC_ABI_MISMATCH,
    /// Codec does not implement the requested capability.
    Incapable = AOM_CODEC_INCAPABLE,
    /// Bitstream is not supported by this decoder.
    UnsupportedBitstream = AOM_CODEC_UNSUP_BITSTREAM,
    /// Bitstream requires an unsupported feature.
    UnsupportedFeature = AOM_CODEC_UNSUP_FEATURE,
    /// Corrupt frame detected.
    CorruptFrame = AOM_CODEC_CORRUPT_FRAME,
    /// Invalid parameter or configuration.
    InvalidParam = AOM_CODEC_INVALID_PARAM,
    /// End of iterated list.
    ListEnd = AOM_CODEC_LIST_END,
}

impl ErrorCode {
    /// Numeric libaom status code.
    pub const fn raw(self) -> u32 {
        self as u32
    }

    /// Converts a raw non-zero libaom status code into an [`ErrorCode`].
    pub const fn from_raw(code: u32) -> Option<Self> {
        match code {
            AOM_CODEC_ERROR => Some(Self::Unspecified),
            AOM_CODEC_MEM_ERROR => Some(Self::OutOfMemory),
            AOM_CODEC_ABI_MISMATCH => Some(Self::AbiMismatch),
            AOM_CODEC_INCAPABLE => Some(Self::Incapable),
            AOM_CODEC_UNSUP_BITSTREAM => Some(Self::UnsupportedBitstream),
            AOM_CODEC_UNSUP_FEATURE => Some(Self::UnsupportedFeature),
            AOM_CODEC_CORRUPT_FRAME => Some(Self::CorruptFrame),
            AOM_CODEC_INVALID_PARAM => Some(Self::InvalidParam),
            AOM_CODEC_LIST_END => Some(Self::ListEnd),
            _ => None,
        }
    }

    /// Human-readable message for this error code.
    pub const fn as_str(self) -> &'static str {
        err_code_to_str(self as u32)
    }
}

/// Error returned by libaom operations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    code: ErrorCode,
    detail: Option<String>,
}

impl Error {
    pub(crate) fn new(code: ErrorCode, detail: Option<String>) -> Self {
        Self { code, detail }
    }

    /// The error category.
    pub const fn code(&self) -> ErrorCode {
        self.code
    }

    /// Static description of [`Error::code`].
    pub const fn message(&self) -> &'static str {
        self.code.as_str()
    }

    /// Optional detailed diagnostic from libaom.
    pub fn detail(&self) -> Option<&str> {
        self.detail.as_deref()
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.detail {
            Some(detail) => write!(f, "{}: {detail}", self.message()),
            None => f.write_str(self.message()),
        }
    }
}

impl std::error::Error for Error {}

/// Planar YUV pixel layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PixelFormat {
    /// Monochrome (luma plane only).
    I400,
    /// 4:2:0 subsampled chroma (half width and half height).
    I420,
    /// 4:2:2 subsampled chroma (half width, full height).
    I422,
    /// 4:4:4 full-resolution chroma.
    I444,
}

impl PixelFormat {
    /// Horizontal and vertical chroma shift (`(x_shift, y_shift)`).
    pub const fn chroma_shift(self) -> (u32, u32) {
        match self {
            Self::I400 | Self::I420 => (1, 1),
            Self::I422 => (1, 0),
            Self::I444 => (0, 0),
        }
    }

    /// Number of active planes (`1` for [`I400`](Self::I400), `3` otherwise).
    pub const fn plane_count(self) -> usize {
        match self {
            Self::I400 => 1,
            Self::I420 | Self::I422 | Self::I444 => 3,
        }
    }
}

/// Sample value range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum ColorRange {
    /// Studio (limited/MPEG) range.
    Studio = AOM_CR_STUDIO_RANGE,
    /// Full (JPEG/PC) range.
    Full = AOM_CR_FULL_RANGE,
}

/// Color signaling metadata attached to a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColorInfo {
    /// CICP color primaries code.
    pub primaries: u16,
    /// CICP transfer characteristics code.
    pub transfer: u16,
    /// CICP matrix coefficients code.
    pub matrix: u16,
    /// Sample range.
    pub range: ColorRange,
    /// Chroma sample position code.
    pub chroma_sample_position: u32,
}

/// OBU metadata payload attached to a decoded picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Metadata<'a> {
    /// AV1 OBU metadata type identifier.
    pub kind: u32,
    /// Raw metadata payload bytes.
    pub payload: &'a [u8],
}

/// Encoder usage preset.
#[cfg(feature = "encode")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Usage {
    /// General high-quality video encoding.
    GoodQuality = AOM_USAGE_GOOD_QUALITY,
    /// Low-latency real-time encoding.
    Realtime = AOM_USAGE_REALTIME,
    /// Still-image / all-intra encoding.
    AllIntra = AOM_USAGE_ALL_INTRA,
}

/// Rate-control mode (`rc_end_usage`).
#[cfg(feature = "encode")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum RateControlMode {
    /// Variable bitrate.
    Vbr = AOM_VBR,
    /// Constant bitrate.
    Cbr = AOM_CBR,
    /// Constrained quality.
    Cq = AOM_CQ,
    /// Constant quality.
    Q = AOM_Q,
}

/// Distortion metric used to tune the encoder.
#[cfg(feature = "encode")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
#[non_exhaustive]
pub enum TuneMetric {
    /// Peak signal-to-noise ratio.
    Psnr = AOM_TUNE_PSNR,
    /// Structural similarity.
    Ssim = AOM_TUNE_SSIM,
    /// VMAF with preprocessing (disabled when `CONFIG_TUNE_VMAF=0`).
    VmafWithPreprocessing = AOM_TUNE_VMAF_WITH_PREPROCESSING,
    /// VMAF without preprocessing (disabled when `CONFIG_TUNE_VMAF=0`).
    VmafWithoutPreprocessing = AOM_TUNE_VMAF_WITHOUT_PREPROCESSING,
    /// VMAF max gain (disabled when `CONFIG_TUNE_VMAF=0`).
    VmafMaxGain = AOM_TUNE_VMAF_MAX_GAIN,
    /// VMAF negative max gain (disabled when `CONFIG_TUNE_VMAF=0`).
    VmafNegMaxGain = AOM_TUNE_VMAF_NEG_MAX_GAIN,
    /// Butteraugli (disabled when `CONFIG_TUNE_BUTTERAUGLI=0`).
    Butteraugli = AOM_TUNE_BUTTERAUGLI,
    /// VMAF saliency map.
    VmafSaliencyMap = AOM_TUNE_VMAF_SALIENCY_MAP,
    /// Image quality still-image tuning.
    Iq = AOM_TUNE_IQ,
    /// SSIMULACRA 2 perceptual tuning.
    Ssimulacra2 = AOM_TUNE_SSIMULACRA2,
}

/// Encoder superblock size selection.
#[cfg(feature = "encode")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum SuperblockSize {
    /// 64x64 superblocks.
    Size64x64 = AOM_SUPERBLOCK_SIZE_64X64,
    /// 128x128 superblocks.
    Size128x128 = AOM_SUPERBLOCK_SIZE_128X128,
    /// Dynamic superblock size selection.
    Dynamic = AOM_SUPERBLOCK_SIZE_DYNAMIC,
}

/// Per-frame flags passed to [`Encoder::encode`].
#[cfg(feature = "encode")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EncodeFlags(u32);

#[cfg(feature = "encode")]
impl EncodeFlags {
    /// No special frame flags.
    pub const NONE: Self = Self(0);
    /// Force this frame to be a keyframe.
    pub const FORCE_KEYFRAME: Self = Self(1);
    /// Do not reference the LAST frame.
    pub const NO_REF_LAST: Self = Self(65536);
    /// Do not reference the LAST2 frame.
    pub const NO_REF_LAST2: Self = Self(131072);
    /// Do not reference the LAST3 frame.
    pub const NO_REF_LAST3: Self = Self(262144);
    /// Do not reference the golden frame.
    pub const NO_REF_GF: Self = Self(524288);
    /// Do not reference the alt-ref frame.
    pub const NO_REF_ARF: Self = Self(1048576);
    /// Do not reference the backward-ref frame.
    pub const NO_REF_BWD: Self = Self(2097152);
    /// Do not reference the alt-ref2 frame.
    pub const NO_REF_ARF2: Self = Self(4194304);
    /// Do not update the LAST frame buffer.
    pub const NO_UPD_LAST: Self = Self(8388608);
    /// Do not update the golden frame buffer.
    pub const NO_UPD_GF: Self = Self(16777216);
    /// Do not update the alt-ref frame buffer.
    pub const NO_UPD_ARF: Self = Self(33554432);
    /// Do not update entropy probabilities.
    pub const NO_UPD_ENTROPY: Self = Self(67108864);
    /// Do not use reference-frame motion vectors.
    pub const NO_REF_FRAME_MVS: Self = Self(134217728);
    /// Encode this frame in error-resilient mode.
    pub const ERROR_RESILIENT: Self = Self(268435456);
    /// Mark this frame as a switch frame.
    pub const SET_S_FRAME: Self = Self(536870912);
    /// Set `primary_ref_frame` to `PRIMARY_REF_NONE`.
    pub const SET_PRIMARY_REF_NONE: Self = Self(1073741824);

    /// Creates flags from raw bitmask bits.
    pub const fn from_bits(bits: u32) -> Self {
        Self(bits)
    }

    /// Raw bitmask value.
    pub const fn bits(self) -> u32 {
        self.0
    }
}

#[cfg(feature = "encode")]
impl BitOr for EncodeFlags {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

#[cfg(feature = "encode")]
impl BitOrAssign for EncodeFlags {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

/// Flags describing an encoded [`FramePacket`].
#[cfg(feature = "encode")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameFlags(u32);

#[cfg(feature = "encode")]
impl FrameFlags {
    /// Frame is a keyframe.
    pub const KEY: Self = Self(1);
    /// Frame can be dropped without breaking subsequent frames.
    pub const DROPPABLE: Self = Self(2);
    /// Frame is intra-only.
    pub const INTRA_ONLY: Self = Self(16);
    /// Frame is a switch frame.
    pub const SWITCH: Self = Self(32);
    /// Frame is error-resilient.
    pub const ERROR_RESILIENT: Self = Self(64);
    /// Frame is a delayed random-access point.
    pub const DELAYED_RANDOM_ACCESS_POINT: Self = Self(128);

    pub(crate) const fn from_bits(bits: u32) -> Self {
        Self(bits)
    }

    /// Raw libaom frame flags bitmask.
    pub const fn bits(self) -> u32 {
        self.0
    }

    /// Returns `true` if this packet contains a keyframe.
    pub const fn is_key(self) -> bool {
        self.0 & Self::KEY.0 != 0
    }
}

/// Encoder configuration initialized from a [`Usage`] preset.
#[cfg(feature = "encode")]
#[derive(Clone, Copy)]
pub struct EncodeConfig(RawEncCfg);

#[cfg(feature = "encode")]
impl fmt::Debug for EncodeConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EncodeConfig")
            .field("usage", &self.0 .0.g_usage)
            .field("width", &self.0 .0.g_w)
            .field("height", &self.0 .0.g_h)
            .field("profile", &self.0 .0.g_profile)
            .field("bit_depth", &self.0 .0.g_bit_depth)
            .field("monochrome", &self.monochrome())
            .field("threads", &self.0 .0.g_threads)
            .field("end_usage", &self.end_usage())
            .finish()
    }
}

#[cfg(feature = "encode")]
impl EncodeConfig {
    /// Loads libaom's default encoder configuration for `usage`.
    pub fn default_for(usage: Usage) -> Result<Self, Error> {
        enc_config_default(usage as u32).map(Self)
    }

    /// Loads libaom's default encoder configuration for a raw usage code.
    #[doc(hidden)]
    pub fn default_for_raw_usage(usage: u32) -> Result<Self, Error> {
        enc_config_default(usage).map(Self)
    }

    /// Raw usage preset code (`g_usage`).
    pub const fn usage(&self) -> u32 {
        self.0 .0.g_usage
    }

    /// Frame width in pixels (`g_w`).
    pub const fn width(&self) -> u32 {
        self.0 .0.g_w
    }

    /// Frame height in pixels (`g_h`).
    pub const fn height(&self) -> u32 {
        self.0 .0.g_h
    }

    /// Sets frame width and height in pixels (`g_w`, `g_h`).
    pub fn set_size(&mut self, width: u32, height: u32) -> &mut Self {
        self.0 .0.g_w = width;
        self.0 .0.g_h = height;
        self
    }

    /// Bitstream profile (`0`, `1`, or `2`).
    pub const fn profile(&self) -> u32 {
        self.0 .0.g_profile
    }

    /// Sets the bitstream profile (`g_profile`).
    pub fn set_profile(&mut self, profile: u32) -> &mut Self {
        self.0 .0.g_profile = profile;
        self
    }

    /// Coded sample bit depth (`8`, `10`, or `12`).
    pub const fn bit_depth(&self) -> u32 {
        self.0 .0.g_bit_depth
    }

    /// Sets both coded and input bit depth (`g_bit_depth`, `g_input_bit_depth`).
    pub fn set_bit_depth(&mut self, depth: u32) -> &mut Self {
        self.0 .0.g_bit_depth = depth;
        self.0 .0.g_input_bit_depth = depth;
        self
    }

    /// Input sample bit depth (`g_input_bit_depth`).
    pub const fn input_bit_depth(&self) -> u32 {
        self.0 .0.g_input_bit_depth
    }

    /// Sets `g_input_bit_depth` independently of `g_bit_depth`.
    pub fn set_input_bit_depth(&mut self, depth: u32) -> &mut Self {
        self.0 .0.g_input_bit_depth = depth;
        self
    }

    /// Whether monochrome coding is enabled.
    pub const fn monochrome(&self) -> bool {
        self.0 .0.monochrome != 0
    }

    /// Enables or disables monochrome coding (`monochrome`).
    pub fn set_monochrome(&mut self, monochrome: bool) -> &mut Self {
        self.0 .0.monochrome = u32::from(monochrome);
        self
    }

    /// Maximum number of encoder threads (`g_threads`).
    pub const fn threads(&self) -> u32 {
        self.0 .0.g_threads
    }

    /// Sets the maximum number of encoder threads (`g_threads`).
    pub fn set_threads(&mut self, threads: u32) -> &mut Self {
        self.0 .0.g_threads = threads;
        self
    }

    /// Rate-control mode (`rc_end_usage`).
    pub const fn end_usage(&self) -> RateControlMode {
        match self.0 .0.rc_end_usage {
            AOM_VBR => RateControlMode::Vbr,
            AOM_CBR => RateControlMode::Cbr,
            AOM_CQ => RateControlMode::Cq,
            _ => RateControlMode::Q,
        }
    }

    /// Sets the rate-control mode (`rc_end_usage`).
    pub fn set_end_usage(&mut self, mode: RateControlMode) -> &mut Self {
        self.0 .0.rc_end_usage = mode as u32;
        self
    }

    /// Target bitrate in kbps (`rc_target_bitrate`).
    pub const fn target_bitrate(&self) -> u32 {
        self.0 .0.rc_target_bitrate
    }

    /// Sets target bitrate in kbps (`rc_target_bitrate`).
    pub fn set_target_bitrate(&mut self, bitrate: u32) -> &mut Self {
        self.0 .0.rc_target_bitrate = bitrate;
        self
    }

    /// Minimum quantizer (`rc_min_quantizer`).
    pub const fn min_quantizer(&self) -> u32 {
        self.0 .0.rc_min_quantizer
    }

    /// Maximum quantizer (`rc_max_quantizer`).
    pub const fn max_quantizer(&self) -> u32 {
        self.0 .0.rc_max_quantizer
    }

    /// Sets minimum and maximum quantizers (`rc_min_quantizer`, `rc_max_quantizer`).
    pub fn set_quantizer_range(&mut self, min: u32, max: u32) -> &mut Self {
        self.0 .0.rc_min_quantizer = min;
        self.0 .0.rc_max_quantizer = max;
        self
    }

    /// Lookahead lag in frames (`g_lag_in_frames`).
    pub const fn lag_in_frames(&self) -> u32 {
        self.0 .0.g_lag_in_frames
    }

    /// Sets lookahead lag in frames (`g_lag_in_frames`).
    pub fn set_lag_in_frames(&mut self, frames: u32) -> &mut Self {
        self.0 .0.g_lag_in_frames = frames;
        self
    }

    /// Frame count limit (`g_limit`).
    pub const fn limit(&self) -> u32 {
        self.0 .0.g_limit
    }

    /// Sets the frame count limit (`g_limit`).
    pub fn set_limit(&mut self, limit: u32) -> &mut Self {
        self.0 .0.g_limit = limit;
        self
    }

    /// Maximum keyframe interval (`kf_max_dist`).
    pub const fn kf_max_dist(&self) -> u32 {
        self.0 .0.kf_max_dist
    }

    /// Sets maximum keyframe interval (`kf_max_dist`).
    pub fn set_kf_max_dist(&mut self, dist: u32) -> &mut Self {
        self.0 .0.kf_max_dist = dist;
        self
    }

    /// Fixed QP offset mode (`use_fixed_qp_offsets`).
    pub const fn use_fixed_qp_offsets(&self) -> u32 {
        self.0 .0.use_fixed_qp_offsets
    }

    /// Sets fixed QP offset mode (`use_fixed_qp_offsets`).
    pub fn set_use_fixed_qp_offsets(&mut self, mode: u32) -> &mut Self {
        self.0 .0.use_fixed_qp_offsets = mode;
        self
    }

    /// Accesses the underlying configuration struct for oracle field parity tests.
    #[doc(hidden)]
    pub const fn as_raw(&self) -> &aom_codec_enc_cfg_t {
        &self.0 .0
    }
}

/// Typed encoder control commands.
#[cfg(feature = "encode")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum EncoderControl {
    /// Encoder speed/effort setting (`AOME_SET_CPUUSED`).
    CpuUsed(i32),
    /// Constant-quality level (`AOME_SET_CQ_LEVEL`).
    CqLevel(u32),
    /// Enables or disables lossless coding (`AV1E_SET_LOSSLESS`).
    Lossless(bool),
    /// Log2 number of tile rows (`AV1E_SET_TILE_ROWS`).
    TileRows(u32),
    /// Log2 number of tile columns (`AV1E_SET_TILE_COLUMNS`).
    TileColumns(u32),
    /// Enables or disables row-based multithreading (`AV1E_SET_ROW_MT`).
    RowMt(bool),
    /// Sets the tuning metric (`AOME_SET_TUNING`).
    Tuning(TuneMetric),
    /// Skips post-processing loop filters (`AV1E_SET_SKIP_POSTPROC_FILTERING`).
    SkipPostprocFiltering(bool),
    /// Sets CICP color primaries (`AV1E_SET_COLOR_PRIMARIES`).
    ColorPrimaries(i32),
    /// Sets CICP transfer characteristics (`AV1E_SET_TRANSFER_CHARACTERISTICS`).
    TransferCharacteristics(i32),
    /// Sets CICP matrix coefficients (`AV1E_SET_MATRIX_COEFFICIENTS`).
    MatrixCoefficients(i32),
    /// Sets chroma sample position (`AV1E_SET_CHROMA_SAMPLE_POSITION`).
    ChromaSamplePosition(i32),
    /// Sets sample color range (`AV1E_SET_COLOR_RANGE`).
    ColorRange(ColorRange),
    /// Enables or disables quantization matrices (`AV1E_SET_ENABLE_QM`).
    EnableQm(bool),
    /// Minimum quantization matrix level (`AV1E_SET_QM_MIN`).
    QmMin(u32),
    /// Maximum quantization matrix level (`AV1E_SET_QM_MAX`).
    QmMax(u32),
    /// Enables or disables CDEF (`AV1E_SET_ENABLE_CDEF`).
    EnableCdef(bool),
    /// Enables or disables loop restoration (`AV1E_SET_ENABLE_RESTORATION`).
    EnableRestoration(bool),
    /// Adaptive quantization mode (`AV1E_SET_AQ_MODE`).
    AqMode(u32),
    /// Delta-q mode (`AV1E_SET_DELTAQ_MODE`).
    DeltaqMode(u32),
    /// Filter sharpness (`AOME_SET_SHARPNESS`).
    Sharpness(u32),
    /// Content tuning hint (`AV1E_SET_TUNE_CONTENT`).
    TuneContent(i32),
    /// Superblock size (`AV1E_SET_SUPERBLOCK_SIZE`).
    SuperblockSize(SuperblockSize),
    /// Enables or disables palette prediction (`AV1E_SET_ENABLE_PALETTE`).
    EnablePalette(bool),
    /// Enables or disables IntraBC (`AV1E_SET_ENABLE_INTRABC`).
    EnableIntrabc(bool),
    /// Built-in film grain test vector index (`AV1E_SET_FILM_GRAIN_TEST_VECTOR`).
    FilmGrainTestVector(i32),
    /// Number of spatial layers (`AOME_SET_NUMBER_SPATIAL_LAYERS`).
    NumberSpatialLayers(i32),
    /// Spatial layer index of the next frame (`AOME_SET_SPATIAL_LAYER_ID`).
    SpatialLayerId(i32),
}

/// A validated uncompressed planar YUV frame borrowed for [`Encoder::encode`].
#[cfg(feature = "encode")]
pub struct Frame<'a> {
    img: aom_image_t,
    _marker: PhantomData<&'a [u8]>,
}

#[cfg(feature = "encode")]
impl<'a> Frame<'a> {
    /// Builds an 8-bit frame from borrowed plane slices and byte strides.
    ///
    /// For [`PixelFormat::I400`], only `planes[0]` and `strides[0]` are used.
    pub fn from_u8(
        width: u32,
        height: u32,
        format: PixelFormat,
        planes: [&'a [u8]; 3],
        strides: [usize; 3],
    ) -> Result<Self, Error> {
        let refs = match format {
            PixelFormat::I400 => [Some(PlaneRef::from_u8(planes[0], strides[0])), None, None],
            _ => [
                Some(PlaneRef::from_u8(planes[0], strides[0])),
                Some(PlaneRef::from_u8(planes[1], strides[1])),
                Some(PlaneRef::from_u8(planes[2], strides[2])),
            ],
        };
        Self::from_planes(width, height, false, format, refs)
    }

    /// Builds a 10- or 12-bit frame from borrowed native-endian `u16` plane
    /// slices and per-plane strides in `u16` samples.
    ///
    /// For [`PixelFormat::I400`], only `planes[0]` and `strides[0]` are used.
    pub fn from_u16(
        width: u32,
        height: u32,
        format: PixelFormat,
        planes: [&'a [u16]; 3],
        strides: [usize; 3],
    ) -> Result<Self, Error> {
        let refs = match format {
            PixelFormat::I400 => [Some(PlaneRef::from_u16(planes[0], strides[0])), None, None],
            _ => [
                Some(PlaneRef::from_u16(planes[0], strides[0])),
                Some(PlaneRef::from_u16(planes[1], strides[1])),
                Some(PlaneRef::from_u16(planes[2], strides[2])),
            ],
        };
        Self::from_planes(width, height, true, format, refs)
    }

    /// Builds a frame from validated [`PlaneRef`] descriptors.
    pub fn from_planes(
        width: u32,
        height: u32,
        high_bit_depth: bool,
        format: PixelFormat,
        planes: [Option<PlaneRef<'a>>; 3],
    ) -> Result<Self, Error> {
        let invalid = || Error::new(ErrorCode::InvalidParam, None);
        if width == 0 || height == 0 {
            return Err(invalid());
        }
        let sample_bytes = if high_bit_depth { 2usize } else { 1usize };
        let (shift_x, shift_y) = format.chroma_shift();
        let count = format.plane_count();
        for (index, slot) in planes.iter().enumerate().take(count) {
            let plane = slot.ok_or_else(invalid)?;
            if plane.data.is_null() {
                return Err(invalid());
            }
            if high_bit_depth && ((plane.data as usize) % 2 != 0 || plane.stride % 2 != 0) {
                return Err(invalid());
            }
            let pw = if index == 0 {
                width
            } else {
                width.checked_add(shift_x).ok_or_else(invalid)? >> shift_x
            } as usize;
            let ph = if index == 0 {
                height
            } else {
                height.checked_add(shift_y).ok_or_else(invalid)? >> shift_y
            } as usize;
            let row_bytes = pw.checked_mul(sample_bytes).ok_or_else(invalid)?;
            if plane.stride < row_bytes || plane.stride > i32::MAX as usize {
                return Err(invalid());
            }
            let required = ph
                .saturating_sub(1)
                .checked_mul(plane.stride)
                .and_then(|bytes| bytes.checked_add(row_bytes))
                .ok_or_else(invalid)?;
            if plane.byte_len < required {
                return Err(invalid());
            }
        }
        if count == 3 {
            let u_stride = planes[1].ok_or_else(invalid)?.stride;
            let v_stride = planes[2].ok_or_else(invalid)?.stride;
            if u_stride != v_stride {
                return Err(invalid());
            }
        }
        Ok(Self {
            img: build_frame_image(width, height, high_bit_depth, format, planes),
            _marker: PhantomData,
        })
    }
}

/// One compressed AV1 frame packet emitted by [`Encoder`].
#[cfg(feature = "encode")]
#[derive(Clone, Copy, Debug)]
pub struct FramePacket<'a> {
    /// Compressed AV1 bitstream bytes (valid until the next encoder call).
    pub data: &'a [u8],
    /// Presentation timestamp.
    pub pts: i64,
    /// Frame duration.
    pub duration: u64,
    /// Frame metadata flags.
    pub flags: FrameFlags,
    /// Partition identifier.
    pub partition_id: i32,
    /// Size of the visible frame in bytes.
    pub vis_frame_size: usize,
}

/// One packet emitted by [`Encoder::encode`] or [`Encoder::flush`].
#[cfg(feature = "encode")]
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum Packet<'a> {
    /// Compressed AV1 frame payload.
    Frame(FramePacket<'a>),
    /// Non-frame packet (for example statistics or PSNR packets).
    Other {
        /// Raw libaom packet kind code.
        kind: u32,
    },
}

/// Iterator over packets produced by the most recent [`Encoder::encode`] or
/// [`Encoder::flush`] call.
#[cfg(feature = "encode")]
pub struct Packets<'a> {
    ctx: &'a mut CodecContext,
}

#[cfg(feature = "encode")]
impl<'a> Packets<'a> {
    /// Returns the next packet emitted by the encoder, if any.
    pub fn next_packet(&mut self) -> Option<Packet<'_>> {
        enc_next_packet(self.ctx)
    }
}

/// Encodes planar YUV frames into AV1 bitstreams.
///
/// A lack of memory ([`ErrorCode::OutOfMemory`]) or of threads is final: every
/// later call returns the same error, because the encoder may miss buffers or
/// workers it needs. Open a new encoder to try again.
#[cfg(feature = "encode")]
pub struct Encoder {
    ctx: CodecContext,
}

#[cfg(feature = "encode")]
impl Encoder {
    /// Opens a new AV1 encoder from `config`.
    ///
    /// Automatically enables high-bit-depth mode when `config.bit_depth() > 8`.
    pub fn open(config: &EncodeConfig) -> Result<Self, Error> {
        Self::open_with_high_bit_depth(config, config.bit_depth() > 8)
    }

    /// Opens an AV1 encoder with explicit high-bit-depth flag control.
    #[doc(hidden)]
    pub fn open_with_high_bit_depth(
        config: &EncodeConfig,
        high_bit_depth: bool,
    ) -> Result<Self, Error> {
        let flags = if high_bit_depth {
            AOM_CODEC_USE_HIGHBITDEPTH as aom_codec_flags_t
        } else {
            0
        };
        enc_open(&config.0 .0, flags).map(|ctx| Self { ctx })
    }

    /// Updates mutable encoder settings dynamically between frames.
    ///
    /// Returns [`ErrorCode::InvalidParam`] for dimension changes with nonzero
    /// `lag_in_frames`, or changes to the profile or monochrome setting while
    /// frames are queued.
    pub fn set_config(&mut self, config: &EncodeConfig) -> Result<(), Error> {
        enc_set_config(&mut self.ctx, &config.0 .0)
    }

    /// Applies a typed encoder control.
    pub fn set_control(&mut self, control: EncoderControl) -> Result<(), Error> {
        match control {
            EncoderControl::CpuUsed(v) => self.ctx.control_int(AOME_SET_CPUUSED as i32, v),
            EncoderControl::CqLevel(v) => self.ctx.control_uint(AOME_SET_CQ_LEVEL as i32, v),
            EncoderControl::Lossless(v) => self
                .ctx
                .control_uint(AV1E_SET_LOSSLESS as i32, u32::from(v)),
            EncoderControl::TileRows(v) => self.ctx.control_uint(AV1E_SET_TILE_ROWS as i32, v),
            EncoderControl::TileColumns(v) => {
                self.ctx.control_uint(AV1E_SET_TILE_COLUMNS as i32, v)
            }
            EncoderControl::RowMt(v) => self.ctx.control_uint(AV1E_SET_ROW_MT as i32, u32::from(v)),
            EncoderControl::Tuning(metric) => {
                self.ctx.control_int(AOME_SET_TUNING as i32, metric as i32)
            }
            EncoderControl::SkipPostprocFiltering(v) => self
                .ctx
                .control_uint(AV1E_SET_SKIP_POSTPROC_FILTERING as i32, u32::from(v)),
            EncoderControl::ColorPrimaries(v) => {
                self.ctx.control_int(AV1E_SET_COLOR_PRIMARIES as i32, v)
            }
            EncoderControl::TransferCharacteristics(v) => self
                .ctx
                .control_int(AV1E_SET_TRANSFER_CHARACTERISTICS as i32, v),
            EncoderControl::MatrixCoefficients(v) => {
                self.ctx.control_int(AV1E_SET_MATRIX_COEFFICIENTS as i32, v)
            }
            EncoderControl::ChromaSamplePosition(v) => self
                .ctx
                .control_int(AV1E_SET_CHROMA_SAMPLE_POSITION as i32, v),
            EncoderControl::ColorRange(range) => self
                .ctx
                .control_int(AV1E_SET_COLOR_RANGE as i32, range as i32),
            EncoderControl::EnableQm(v) => self
                .ctx
                .control_uint(AV1E_SET_ENABLE_QM as i32, u32::from(v)),
            EncoderControl::QmMin(v) => self.ctx.control_uint(AV1E_SET_QM_MIN as i32, v),
            EncoderControl::QmMax(v) => self.ctx.control_uint(AV1E_SET_QM_MAX as i32, v),
            EncoderControl::EnableCdef(v) => self
                .ctx
                .control_uint(AV1E_SET_ENABLE_CDEF as i32, u32::from(v)),
            EncoderControl::EnableRestoration(v) => self
                .ctx
                .control_uint(AV1E_SET_ENABLE_RESTORATION as i32, u32::from(v)),
            EncoderControl::AqMode(v) => self.ctx.control_uint(AV1E_SET_AQ_MODE as i32, v),
            EncoderControl::DeltaqMode(v) => self.ctx.control_uint(AV1E_SET_DELTAQ_MODE as i32, v),
            EncoderControl::Sharpness(v) => self.ctx.control_uint(AOME_SET_SHARPNESS as i32, v),
            EncoderControl::TuneContent(v) => self.ctx.control_int(AV1E_SET_TUNE_CONTENT as i32, v),
            EncoderControl::SuperblockSize(size) => self
                .ctx
                .control_uint(AV1E_SET_SUPERBLOCK_SIZE as i32, size as u32),
            EncoderControl::EnablePalette(v) => self
                .ctx
                .control_int(AV1E_SET_ENABLE_PALETTE as i32, i32::from(v)),
            EncoderControl::EnableIntrabc(v) => self
                .ctx
                .control_int(AV1E_SET_ENABLE_INTRABC as i32, i32::from(v)),
            EncoderControl::FilmGrainTestVector(v) => self
                .ctx
                .control_int(AV1E_SET_FILM_GRAIN_TEST_VECTOR as i32, v),
            EncoderControl::NumberSpatialLayers(v) => self
                .ctx
                .control_int(AOME_SET_NUMBER_SPATIAL_LAYERS as i32, v),
            EncoderControl::SpatialLayerId(v) => {
                self.ctx.control_int(AOME_SET_SPATIAL_LAYER_ID as i32, v)
            }
        }
    }

    /// Passes an unregistered control ID (`999_999`) for error-parity tests.
    #[doc(hidden)]
    pub fn set_unknown_control(&mut self, value: i32) -> Result<(), Error> {
        self.ctx.control_int(999_999, value)
    }

    /// Passes a raw integer tuning metric to `AOME_SET_TUNING` for rejection tests.
    #[doc(hidden)]
    pub fn set_raw_tuning(&mut self, metric: i32) -> Result<(), Error> {
        self.ctx.control_int(AOME_SET_TUNING as i32, metric)
    }

    /// Applies a named libaom key/value option string.
    pub fn set_option(&mut self, name: &str, value: &str) -> Result<(), Error> {
        let name = CString::new(name).map_err(|_| Error::new(ErrorCode::InvalidParam, None))?;
        let value = CString::new(value).map_err(|_| Error::new(ErrorCode::InvalidParam, None))?;
        self.set_option_cstr(&name, &value)
    }

    /// Applies a named libaom option from pre-built C strings without allocation.
    pub fn set_option_cstr(&mut self, name: &CStr, value: &CStr) -> Result<(), Error> {
        self.ctx.set_option(name, value)
    }

    /// Encodes one input frame and returns the packets emitted for it.
    ///
    /// Returns [`ErrorCode::InvalidParam`] if `frame`'s pixel format
    /// (monochrome vs. color or chroma subsampling), dimensions, or bit depth
    /// do not match the encoder's active configuration (including after
    /// [`Encoder::set_config`]), or if its chroma subsampling differs from
    /// that of frames still queued for encoding.
    /// Returns [`ErrorCode::UnsupportedBitstream`] if an all-intra frame using
    /// perceptual or user-rating Delta-Q exceeds the locked sequence dimensions.
    pub fn encode(
        &mut self,
        frame: &Frame<'_>,
        pts: i64,
        duration: u32,
        flags: EncodeFlags,
    ) -> Result<Packets<'_>, Error> {
        enc_encode(&mut self.ctx, Some(&frame.img), pts, duration, flags.bits())?;
        Ok(Packets { ctx: &mut self.ctx })
    }

    /// Signals end-of-stream and returns any remaining lagged packets.
    pub fn flush(
        &mut self,
        pts: i64,
        duration: u32,
        flags: EncodeFlags,
    ) -> Result<Packets<'_>, Error> {
        enc_encode(&mut self.ctx, None, pts, duration, flags.bits())?;
        Ok(Packets { ctx: &mut self.ctx })
    }

    /// Reads tightly packed reconstructed samples of the most recently encoded
    /// frame (`AV1_GET_NEW_FRAME_IMAGE`) for internal encoder-decoder parity tests.
    #[doc(hidden)]
    pub fn reconstructed_samples(&mut self, planes: usize) -> Result<Vec<u16>, Error> {
        let img = self.ctx.new_frame_image()?;
        Ok(image_samples(&img, planes))
    }
}

/// Decoder configuration passed to [`Decoder::open`].
#[cfg(feature = "decode")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DecodeConfig {
    /// Maximum number of decoder threads (`0` lets libaom pick its default).
    pub threads: u32,
    /// Allow low-bit-depth (8-bit) decoding paths.
    pub allow_lowbitdepth: bool,
}

#[cfg(feature = "decode")]
impl Default for DecodeConfig {
    fn default() -> Self {
        Self {
            threads: 1,
            allow_lowbitdepth: true,
        }
    }
}

/// Typed decoder control commands.
#[cfg(feature = "decode")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum DecoderControl {
    /// Maximum frame pixel count (`AOMD_SET_FRAME_SIZE_LIMIT`).
    FrameSizeLimit(u32),
    /// Operating point index (`AV1D_SET_OPERATING_POINT`).
    OperatingPoint(i32),
    /// Output every spatial layer instead of only the highest (`AV1D_SET_OUTPUT_ALL_LAYERS`).
    OutputAllLayers(bool),
    /// Enables or disables row-based multithreading (`AV1D_SET_ROW_MT`).
    RowMt(bool),
    /// Skips film-grain synthesis (`AV1D_SET_SKIP_FILM_GRAIN`).
    SkipFilmGrain(bool),
}

/// Stream header summary returned by [`peek_stream_info`] or [`Decoder::stream_info`].
#[cfg(feature = "decode")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StreamInfo {
    /// Frame width in pixels.
    pub width: u32,
    /// Frame height in pixels.
    pub height: u32,
    /// Whether the stream starts with a keyframe.
    pub is_keyframe: bool,
    /// Number of spatial layers.
    pub number_spatial_layers: u32,
    /// Number of temporal layers.
    pub number_temporal_layers: u32,
    /// Whether Annex-B framing is signaled.
    pub is_annexb: bool,
}

#[cfg(feature = "decode")]
impl StreamInfo {
    pub(crate) const fn from_raw(si: aom_codec_stream_info_t) -> Self {
        Self {
            width: si.w,
            height: si.h,
            is_keyframe: si.is_kf != 0,
            number_spatial_layers: si.number_spatial_layers,
            number_temporal_layers: si.number_temporal_layers,
            is_annexb: si.is_annexb != 0,
        }
    }
}

/// Parses AV1 stream information from `data` without opening a [`Decoder`].
#[cfg(feature = "decode")]
pub fn peek_stream_info(data: &[u8]) -> Result<StreamInfo, Error> {
    dec_peek_stream_info(data)
}

/// A decoded picture borrowed from its [`Decoder`].
#[cfg(feature = "decode")]
pub struct Picture<'a> {
    img: &'a aom_image_t,
}

#[cfg(feature = "decode")]
impl<'a> Picture<'a> {
    pub(crate) const fn from_raw(img: &'a aom_image_t) -> Self {
        Self { img }
    }

    /// Display width in pixels (`d_w`).
    pub const fn width(&self) -> u32 {
        self.img.d_w
    }

    /// Display height in pixels (`d_h`).
    pub const fn height(&self) -> u32 {
        self.img.d_h
    }

    /// Coded sample bit depth (`8`, `10`, or `12`).
    pub const fn bit_depth(&self) -> u32 {
        self.img.bit_depth
    }

    /// Whether the decoded image is monochrome.
    pub const fn monochrome(&self) -> bool {
        self.img.monochrome != 0
    }

    /// Planar YUV pixel layout, or `None` for non-AV1 image formats.
    pub const fn format(&self) -> Option<PixelFormat> {
        match self.img.fmt & !(AOM_IMG_FMT_HIGHBITDEPTH as u32) {
            AOM_IMG_FMT_I420 if self.img.monochrome != 0 => Some(PixelFormat::I400),
            AOM_IMG_FMT_I420 => Some(PixelFormat::I420),
            AOM_IMG_FMT_I422 => Some(PixelFormat::I422),
            AOM_IMG_FMT_I444 => Some(PixelFormat::I444),
            _ => None,
        }
    }

    /// Raw libaom `aom_img_fmt_t` format code.
    pub const fn raw_format(&self) -> u32 {
        self.img.fmt
    }

    /// Horizontal and vertical chroma shifts.
    pub const fn chroma_shift(&self) -> (u32, u32) {
        (self.img.x_chroma_shift, self.img.y_chroma_shift)
    }

    /// Color signaling attached to this picture.
    pub const fn color(&self) -> ColorInfo {
        ColorInfo {
            primaries: self.img.cp as u16,
            transfer: self.img.tc as u16,
            matrix: self.img.mc as u16,
            range: match self.img.range {
                AOM_CR_STUDIO_RANGE => ColorRange::Studio,
                _ => ColorRange::Full,
            },
            chroma_sample_position: self.img.csp,
        }
    }

    /// Spatial layer index of this picture.
    pub const fn spatial_id(&self) -> i32 {
        self.img.spatial_id
    }

    /// Temporal layer index of this picture.
    pub const fn temporal_id(&self) -> i32 {
        self.img.temporal_id
    }

    /// Borrows plane `index` (`0` = Y, `1` = U, `2` = V).
    ///
    /// Returns `None` for `index >= 3`, for chroma planes of a monochrome
    /// picture, or if the plane pointer is null.
    pub fn plane(&self, index: usize) -> Option<DecodedPlane<'a>> {
        if index >= 3 || (index > 0 && self.monochrome()) {
            return None;
        }
        let data = NonNull::new(self.img.planes[index])?;
        let stride = usize::try_from(self.img.stride[index]).ok()?;
        let (width, height) = if index == 0 {
            (self.img.d_w as usize, self.img.d_h as usize)
        } else {
            (
                (self.img.d_w.wrapping_add(self.img.x_chroma_shift) >> self.img.x_chroma_shift)
                    as usize,
                (self.img.d_h.wrapping_add(self.img.y_chroma_shift) >> self.img.y_chroma_shift)
                    as usize,
            )
        };
        let sample_bytes = if self.img.fmt & (AOM_IMG_FMT_HIGHBITDEPTH as u32) != 0 {
            2
        } else {
            1
        };
        if stride < width.checked_mul(sample_bytes)? {
            return None;
        }
        Some(DecodedPlane {
            data,
            stride,
            width,
            height,
            sample_bytes,
            _marker: PhantomData,
        })
    }

    /// Number of OBU metadata items attached to this picture.
    pub fn metadata_count(&self) -> usize {
        picture_metadata_count(self.img)
    }

    /// Returns metadata item `index`, if present.
    pub fn metadata(&self, index: usize) -> Option<Metadata<'a>> {
        picture_metadata(self.img, index)
    }
}

/// Decodes AV1 bitstreams into planar YUV [`Picture`] views.
///
/// A lack of memory ([`ErrorCode::OutOfMemory`]) or of threads is final: every
/// later call returns the same error, because the decoder may miss buffers or
/// workers it needs. Open a new decoder to try again.
#[cfg(feature = "decode")]
pub struct Decoder {
    ctx: CodecContext,
}

#[cfg(feature = "decode")]
impl Decoder {
    /// Opens a new AV1 decoder with `config`.
    pub fn open(config: DecodeConfig) -> Result<Self, Error> {
        let raw = aom_codec_dec_cfg_t {
            threads: config.threads,
            w: 0,
            h: 0,
            allow_lowbitdepth: u32::from(config.allow_lowbitdepth),
        };
        dec_open(&raw).map(|ctx| Self { ctx })
    }

    /// Applies a typed decoder control.
    pub fn set_control(&mut self, control: DecoderControl) -> Result<(), Error> {
        match control {
            DecoderControl::FrameSizeLimit(v) => {
                self.ctx.control_uint(AOMD_SET_FRAME_SIZE_LIMIT as i32, v)
            }
            DecoderControl::OperatingPoint(v) => {
                self.ctx.control_int(AV1D_SET_OPERATING_POINT as i32, v)
            }
            DecoderControl::OutputAllLayers(v) => self
                .ctx
                .control_int(AV1D_SET_OUTPUT_ALL_LAYERS as i32, i32::from(v)),
            DecoderControl::RowMt(v) => self.ctx.control_uint(AV1D_SET_ROW_MT as i32, u32::from(v)),
            DecoderControl::SkipFilmGrain(v) => self
                .ctx
                .control_int(AV1D_SET_SKIP_FILM_GRAIN as i32, i32::from(v)),
        }
    }

    /// Passes an unregistered control ID (`999_999`) for error-parity tests.
    #[doc(hidden)]
    pub fn set_unknown_control(&mut self, value: i32) -> Result<(), Error> {
        self.ctx.control_int(999_999, value)
    }

    /// Decodes one AV1 temporal unit / sample synchronously.
    ///
    /// Retrieve decoded pictures afterwards with [`next_picture`](Self::next_picture).
    pub fn decode(&mut self, data: &[u8]) -> Result<(), Error> {
        dec_decode(&mut self.ctx, Some(data))
    }

    /// Flushes the decoder at end-of-stream.
    pub fn flush(&mut self) -> Result<(), Error> {
        dec_decode(&mut self.ctx, None)
    }

    /// Returns the next decoded picture from the most recent [`decode`](Self::decode)
    /// or [`flush`](Self::flush) call.
    ///
    /// Returns `Ok(None)` when no more pictures are ready, or `Err` if
    /// retrieving the frame failed (for example, film-grain synthesis OOM).
    pub fn next_picture(&mut self) -> Result<Option<Picture<'_>>, Error> {
        dec_next_picture(&mut self.ctx)
    }

    /// Returns stream information from the most recently decoded sequence header.
    pub fn stream_info(&mut self) -> Result<StreamInfo, Error> {
        dec_stream_info(&mut self.ctx)
    }

    /// Reads tightly packed reconstructed samples (`AV1_GET_NEW_FRAME_IMAGE`)
    /// for internal encoder-decoder parity tests.
    #[doc(hidden)]
    pub fn reconstructed_samples(&mut self, planes: usize) -> Result<Vec<u16>, Error> {
        let img = self.ctx.new_frame_image()?;
        Ok(image_samples(&img, planes))
    }

    /// Reads the signaled Y/U/V quantization matrix levels of the last decoded
    /// frame for internal qmatrix tests.
    #[doc(hidden)]
    pub fn qmatrix_levels(&self) -> Option<[i32; 3]> {
        dec_qmatrix_levels(&self.ctx)
    }
}
