// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/codec_aom.c.

//! The encoder of libaom.
//!
//! The C code also has cases for older versions of libaom. They are not here, because this
//! library always has the same one.

use core::ffi::CStr;
use core::{mem, ptr, slice};

use aom::raw::*;

use super::{controls, Context, Failure};
use crate::avif::{ErrorCode, QUALITY_LOSSLESS, SPEED_DEFAULT};
use crate::boxes::copy_bytes;
use crate::codec::{CodecOption, EncodedSample, ImageEncoder, ImageSettings};
use crate::colr::{ColorPrimaries, MatrixCoefficients, TransferCharacteristics, YuvRange};
use crate::diag::Diagnostics;
use crate::image::{ChromaSamplePosition, Image, PixelFormat};
use crate::plane::Channel;
use crate::utils::push;

controls! {
    AOME_SET_CPUUSED
    AOME_SET_CQ_LEVEL
    AOME_SET_NUMBER_SPATIAL_LAYERS
    AOME_SET_SPATIAL_LAYER_ID
    AOME_SET_TUNING
    AV1E_SET_CHROMA_SAMPLE_POSITION
    AV1E_SET_COLOR_PRIMARIES
    AV1E_SET_COLOR_RANGE
    AV1E_SET_LOSSLESS
    AV1E_SET_MATRIX_COEFFICIENTS
    AV1E_SET_SKIP_POSTPROC_FILTERING
    AV1E_SET_TILE_COLUMNS
    AV1E_SET_TILE_ROWS
    AV1E_SET_TRANSFER_CHARACTERISTICS
}

const FAILED: ErrorCode = ErrorCode::UnknownError;
const INVALID_OPTION: ErrorCode = ErrorCode::InvalidCodecSpecificOption;

/// The fastest setting that libavif uses
const MAX_CPU_USED: i32 = 9;
const MAX_THREADS: i32 = 64;
const MAX_QUANTIZER: i32 = 63;

#[derive(Default)]
pub(crate) struct AomEncoder {
    session: Option<Session>,
    /// How many layers of the image are encoded
    layer: u32,
}

struct Session {
    context: Context,
    configuration: aom_codec_enc_cfg_t,
    is_tuned_for_iq: bool,
}

// SAFETY: a context belongs to no thread. Between two calls, its threads only wait for work.
unsafe impl Send for Session {}

/// The metric for the quality, and what follows from it.
struct Tuning {
    /// `None` if an option or an earlier image has already chosen it
    metric: Option<aom_tune_metric>,
    is_for_iq: bool,
}

impl AomEncoder {
    pub fn new() -> Self {
        Self::default()
    }
}

impl ImageEncoder for AomEncoder {
    fn encode(
        &mut self,
        image: &Image,
        settings: &ImageSettings,
        diag: &mut Diagnostics,
        output: &mut Vec<EncodedSample>,
    ) -> Result<(), ErrorCode> {
        let session = match &mut self.session {
            Some(session) => {
                session.change(settings, diag)?;
                session
            }
            None => self.session.insert(Session::open(image, settings, diag)?),
        };
        let extra_layer_count = settings.fixed.extra_layer_count;
        if self.layer > extra_layer_count {
            diag.report(format_args!(
                "Too many layers sent. Expected {} layers, but got {} layers.",
                extra_layer_count + 1,
                self.layer + 1
            ));
            return Err(ErrorCode::InvalidArgument);
        }
        session.encode(image, settings, self.layer, diag)?;
        session.take_samples(output)?;
        if settings.is_single || extra_layer_count > 0 && extra_layer_count == self.layer {
            self.finish(diag, output)?;
            self.session = None;
        }
        if extra_layer_count > 0 {
            self.layer += 1;
        }
        Ok(())
    }

    fn finish(
        &mut self,
        diag: &mut Diagnostics,
        output: &mut Vec<EncodedSample>,
    ) -> Result<(), ErrorCode> {
        let Some(session) = &mut self.session else {
            return Ok(());
        };
        loop {
            // SAFETY: the context is valid. Without an image, it encodes those that it has.
            let result = unsafe { aom_codec_encode(&mut session.context.0, ptr::null(), 0, 1, 0) };
            let result = session
                .context
                .check("aom_codec_encode() with img=NULL", result);
            result.map_err(report_to(diag))?;
            if session.take_samples(output)? == 0 {
                return Ok(());
            }
        }
    }
}

/// Makes the error of libavif for one of libaom.
fn report_to(diag: &mut Diagnostics) -> impl FnMut(Failure) -> ErrorCode + '_ {
    |failure| {
        diag.report(failure.message);
        FAILED
    }
}

impl Session {
    /// An encoder with the settings for the first image.
    fn open(
        image: &Image,
        settings: &ImageSettings,
        diag: &mut Diagnostics,
    ) -> Result<Self, ErrorCode> {
        let usage = usage(settings);
        let tuning = Tuning::for_first_image(image, settings, usage);
        let quantizer = quality_to_quantizer(settings.quality, tuning.is_for_iq);
        let configuration = configuration(image, settings, usage, quantizer, diag)?;
        let mut session = Self {
            context: Context::open(&configuration).map_err(report_to(diag))?,
            configuration,
            is_tuned_for_iq: tuning.is_for_iq,
        };
        session
            .set_controls(image, settings, &tuning, quantizer)
            .map_err(report_to(diag))?;
        session.set_options(settings, diag)?;
        Ok(session)
    }

    fn set_controls(
        &mut self,
        image: &Image,
        settings: &ImageSettings,
        tuning: &Tuning,
        quantizer: i32,
    ) -> Result<(), Failure> {
        let has_constant_quality = self.has_constant_quality();
        let context = &mut self.context;
        // As in C, errors of these controls do not matter. A value that libaom does not know
        // can only be one for the colors, and this is also in the container.
        if has_constant_quality {
            let _ = context.set(AOME_SET_CQ_LEVEL, quantizer);
        }
        if quantizer == 0 {
            let _ = context.set(AV1E_SET_LOSSLESS, 1);
        }
        for (control, value) in [
            (AV1E_SET_TILE_ROWS, settings.tile_rows_log2),
            (AV1E_SET_TILE_COLUMNS, settings.tile_columns_log2),
        ] {
            if value != 0 {
                let _ = context.set(control, value);
            }
        }
        let layer_count = settings.fixed.extra_layer_count + 1;
        if layer_count > 1 {
            context.set(AOME_SET_NUMBER_SPATIAL_LAYERS, layer_count as i32)?;
        }
        if let Some(cpu_used) = cpu_used(settings) {
            context.set(AOME_SET_CPUUSED, cpu_used)?;
        }
        if settings.is_alpha {
            let _ = context.set(AV1E_SET_COLOR_RANGE, AOM_CR_FULL_RANGE as i32);
        } else {
            let color = &image.color;
            let range = match color.range {
                YuvRange::Limited => AOM_CR_STUDIO_RANGE as i32,
                YuvRange::Full => AOM_CR_FULL_RANGE as i32,
            };
            for (control, value, default) in [
                (
                    AV1E_SET_COLOR_PRIMARIES,
                    color.primaries.0.into(),
                    ColorPrimaries::UNSPECIFIED.0.into(),
                ),
                (
                    AV1E_SET_TRANSFER_CHARACTERISTICS,
                    color.transfer.0.into(),
                    TransferCharacteristics::UNSPECIFIED.0.into(),
                ),
                (
                    AV1E_SET_MATRIX_COEFFICIENTS,
                    color.matrix.0.into(),
                    MatrixCoefficients::UNSPECIFIED.0.into(),
                ),
                (
                    AV1E_SET_CHROMA_SAMPLE_POSITION,
                    image.chroma_sample_position.to_code().into(),
                    ChromaSamplePosition::Unknown.to_code().into(),
                ),
                (AV1E_SET_COLOR_RANGE, range, AOM_CR_STUDIO_RANGE as i32),
            ] {
                if value != default {
                    let _ = context.set(control, value);
                }
            }
        }
        if self.configuration.g_usage == AOM_USAGE_ALL_INTRA {
            // The filters are only useful for images that others refer to.
            let _ = context.set(AV1E_SET_SKIP_POSTPROC_FILTERING, 1);
        }
        match tuning.metric {
            Some(metric) => context.set(AOME_SET_TUNING, metric as i32),
            None => Ok(()),
        }
    }

    /// Uses the settings of another image.
    fn change(
        &mut self,
        settings: &ImageSettings,
        diag: &mut Diagnostics,
    ) -> Result<(), ErrorCode> {
        if let Some(is_for_iq) = explicit_tuning(settings) {
            self.is_tuned_for_iq = is_for_iq;
        }
        let quantizer = quality_to_quantizer(settings.quality, self.is_tuned_for_iq);
        let changes = settings.changes;
        if changes.quality && !self.has_constant_quality() {
            set_quantizers(&mut self.configuration, quantizer);
            // SAFETY: the context is valid, and copies the configuration.
            let result =
                unsafe { aom_codec_enc_config_set(&mut self.context.0, &self.configuration) };
            let result = self.context.check("aom_codec_enc_config_set()", result);
            result.map_err(report_to(diag))?;
        }
        // As in C, errors of these controls do not matter.
        if changes.tile_rows {
            let _ = self
                .context
                .set(AV1E_SET_TILE_ROWS, settings.tile_rows_log2);
        }
        if changes.tile_columns {
            let _ = self
                .context
                .set(AV1E_SET_TILE_COLUMNS, settings.tile_columns_log2);
        }
        if changes.quality {
            if self.has_constant_quality() {
                let _ = self.context.set(AOME_SET_CQ_LEVEL, quantizer);
            }
            let is_lossless = quantizer == 0;
            let _ = self.context.set(AV1E_SET_LOSSLESS, is_lossless.into());
        }
        self.set_options(settings, diag)
    }

    fn set_options(
        &mut self,
        settings: &ImageSettings,
        diag: &mut Diagnostics,
    ) -> Result<(), ErrorCode> {
        for (name, value) in options(settings) {
            // `configuration` has this one.
            if name == c"end-usage" {
                continue;
            }
            // SAFETY: the context and the texts are valid.
            let result =
                unsafe { aom_codec_set_option(&mut self.context.0, name.as_ptr(), value.as_ptr()) };
            let function = format!(
                "aom_codec_set_option(\"{}\", \"{}\")",
                name.to_string_lossy(),
                value.to_string_lossy()
            );
            self.context.check(&function, result).map_err(|failure| {
                diag.report(failure.message);
                INVALID_OPTION
            })?;
        }
        Ok(())
    }

    /// Whether the quality has a level, and not only a range of quantizers.
    fn has_constant_quality(&self) -> bool {
        has_constant_quality(&self.configuration)
    }

    fn encode(
        &mut self,
        image: &Image,
        settings: &ImageSettings,
        layer: u32,
        diag: &mut Diagnostics,
    ) -> Result<(), ErrorCode> {
        if settings.fixed.extra_layer_count > 0 {
            let _ = self.context.set(AOME_SET_SPATIAL_LAYER_ID, layer as i32);
        }
        let mut flags = 0;
        if settings.force_keyframe {
            flags |= AOM_EFLAG_FORCE_KF;
        }
        if layer > 0 {
            // A layer only refers to the one before.
            flags |= AOM_EFLAG_NO_REF_GF
                | AOM_EFLAG_NO_REF_ARF
                | AOM_EFLAG_NO_REF_BWD
                | AOM_EFLAG_NO_REF_ARF2
                | AOM_EFLAG_NO_UPD_GF
                | AOM_EFLAG_NO_UPD_ARF;
        }
        let frame = frame(image, settings.is_alpha)?;
        // SAFETY: the context is valid, and so are the planes of the frame. libaom copies them.
        let result = unsafe { aom_codec_encode(&mut self.context.0, &frame, 0, 1, flags) };
        let result = self.context.check("aom_codec_encode()", result);
        result.map_err(report_to(diag))
    }

    /// Copies the samples that are complete, and returns how many these are.
    fn take_samples(&mut self, output: &mut Vec<EncodedSample>) -> Result<usize, ErrorCode> {
        let mut count = 0;
        let mut position = ptr::null();
        loop {
            // SAFETY: the context is valid. A packet is valid until the context encodes the
            // next image.
            let packet = unsafe {
                let packet = aom_codec_get_cx_data(&mut self.context.0, &mut position);
                packet.as_ref()
            };
            let Some(packet) = packet else {
                return Ok(count);
            };
            if packet.kind != AOM_CODEC_CX_FRAME_PKT {
                continue;
            }
            // SAFETY: a packet of this kind has a frame, and this has its data.
            let (frame, data) = unsafe {
                let frame = packet.data.frame;
                (frame, slice::from_raw_parts(frame.buf.cast(), frame.sz))
            };
            let sample = EncodedSample {
                data: copy_bytes(data)?,
                is_sync: frame.flags & AOM_FRAME_IS_KEY != 0,
            };
            push(output, sample)?;
            count += 1;
        }
    }
}

impl Context {
    fn open(configuration: &aom_codec_enc_cfg_t) -> Result<Self, Failure> {
        let flags = match configuration.g_bit_depth {
            0..=8 => 0,
            _ => AOM_CODEC_USE_HIGHBITDEPTH,
        };
        // SAFETY: zeros are valid for a context without a codec, and libaom initializes it. It
        // copies the configuration.
        unsafe {
            let mut context = mem::zeroed();
            let interface = aom_codec_av1_cx();
            let version = AOM_ENCODER_ABI_VERSION;
            match aom_codec_enc_init_ver(&mut context, interface, configuration, flags, version) {
                AOM_CODEC_OK => Ok(Self(context)),
                _ => Err(Failure::new("aom_codec_enc_init()", &context)),
            }
        }
    }
}

fn configuration(
    image: &Image,
    settings: &ImageSettings,
    usage: u32,
    quantizer: i32,
    diag: &mut Diagnostics,
) -> Result<aom_codec_enc_cfg_t, ErrorCode> {
    let mut configuration = default_configuration(usage).map_err(|message| {
        diag.report(message);
        FAILED
    })?;
    let ImageSettings { fixed, .. } = settings;
    configuration.rc_end_usage = match usage {
        AOM_USAGE_REALTIME => AOM_CBR,
        _ => AOM_Q,
    };
    configuration.g_profile = match (image.depth, image.format) {
        (12, _) => 2,
        _ if settings.is_alpha => 0,
        (_, PixelFormat::Yuv444) => 1,
        (_, PixelFormat::Yuv422) => 2,
        _ => 0,
    };
    configuration.g_bit_depth = image.depth;
    configuration.g_input_bit_depth = image.depth;
    configuration.g_w = image.width;
    configuration.g_h = image.height;
    if settings.is_single {
        configuration.g_limit = 1;
    }
    if usage != AOM_USAGE_ALL_INTRA && fixed.keyframe_interval > 0 {
        configuration.kf_max_dist = fixed.keyframe_interval as u32;
    }
    if fixed.extra_layer_count > 0 {
        configuration.g_limit = fixed.extra_layer_count + 1;
        // libaom returns the sample of a layer before it gets the next one.
        configuration.g_lag_in_frames = 0;
        if configuration.rc_end_usage == AOM_Q {
            // Without offsets, each layer has the quality that the caller has set.
            configuration.use_fixed_qp_offsets = 2;
        }
    }
    if settings.disable_lagged_output {
        configuration.g_lag_in_frames = 0;
    }
    if fixed.max_threads > 1 {
        configuration.g_threads = fixed.max_threads.min(MAX_THREADS) as u32;
    }
    if settings.is_alpha || image.format == PixelFormat::Yuv400 {
        configuration.monochrome = 1;
    }
    for (_, value) in options(settings).filter(|(name, _)| *name == c"end-usage") {
        let modes = [
            (c"vbr", AOM_VBR),
            (c"cbr", AOM_CBR),
            (c"cq", AOM_CQ),
            (c"q", AOM_Q),
        ];
        configuration.rc_end_usage = parse_enumeration(value, &modes).ok_or_else(|| {
            let value = value.to_string_lossy();
            diag.report(format_args!("Invalid value for end-usage: {value}"));
            INVALID_OPTION
        })?;
    }
    set_quantizers(&mut configuration, quantizer);
    Ok(configuration)
}

fn default_configuration(usage: u32) -> Result<aom_codec_enc_cfg_t, String> {
    // SAFETY: zeros are valid for the configuration, and the function replaces them. The text
    // for the error is a constant.
    unsafe {
        let mut configuration = mem::zeroed();
        match aom_codec_enc_config_default(aom_codec_av1_cx(), &mut configuration, usage) {
            AOM_CODEC_OK => Ok(configuration),
            error => {
                let error = CStr::from_ptr(aom_codec_err_to_string(error)).to_string_lossy();
                Err(format!("aom_codec_enc_config_default() failed: {error}"))
            }
        }
    }
}

fn has_constant_quality(configuration: &aom_codec_enc_cfg_t) -> bool {
    matches!(configuration.rc_end_usage, AOM_CQ | AOM_Q)
}

/// Sets the range of quantizers. If the quality has no level, it depends on this range.
fn set_quantizers(configuration: &mut aom_codec_enc_cfg_t, quantizer: i32) {
    let (min, max) = match quantizer {
        _ if has_constant_quality(configuration) => (0, MAX_QUANTIZER),
        0 => (0, 0),
        _ => ((quantizer - 4).max(0), (quantizer + 4).min(MAX_QUANTIZER)),
    };
    configuration.rc_min_quantizer = min as u32;
    configuration.rc_max_quantizer = max as u32;
}

fn cpu_used(settings: &ImageSettings) -> Option<i32> {
    match settings.fixed.speed {
        SPEED_DEFAULT => None,
        speed => Some(speed.clamp(0, MAX_CPU_USED)),
    }
}

fn usage(settings: &ImageSettings) -> u32 {
    if settings.is_single {
        AOM_USAGE_ALL_INTRA
    } else if cpu_used(settings).is_some_and(|cpu_used| cpu_used >= 7) {
        AOM_USAGE_REALTIME
    } else {
        AOM_USAGE_GOOD_QUALITY
    }
}

impl Tuning {
    fn for_first_image(image: &Image, settings: &ImageSettings, usage: u32) -> Self {
        if let Some(is_for_iq) = explicit_tuning(settings) {
            return Self {
                metric: None,
                is_for_iq,
            };
        }
        if settings.quality == QUALITY_LOSSLESS {
            return Self {
                metric: None,
                is_for_iq: false,
            };
        }
        let is_still = usage == AOM_USAGE_ALL_INTRA || settings.fixed.extra_layer_count > 0;
        let metric = if settings.is_alpha {
            AOM_TUNE_PSNR
        } else if is_still && image.color.matrix != MatrixCoefficients::IDENTITY {
            AOM_TUNE_IQ
        } else {
            AOM_TUNE_SSIM
        };
        Self {
            metric: Some(metric),
            is_for_iq: metric == AOM_TUNE_IQ,
        }
    }
}

/// Whether the options choose the tuning for IQ. `None` if they do not choose any.
fn explicit_tuning(settings: &ImageSettings) -> Option<bool> {
    let (_, value) = options(settings)
        .filter(|(name, _)| *name == c"tune")
        .last()?;
    Some(parse_enumeration(value, &[(c"iq", AOM_TUNE_IQ)]).is_some())
}

/// The names and values of the options for these images.
fn options<'a>(settings: &'a ImageSettings) -> impl Iterator<Item = (&'a CStr, &'a CStr)> {
    let is_alpha = settings.is_alpha;
    let options = settings.options.iter();
    options
        .filter_map(move |CodecOption { key, value }| Some((option_name(key, is_alpha)?, &**value)))
}

/// The name of an option without the prefix. `None` if it is not for these images.
fn option_name(key: &CStr, is_alpha: bool) -> Option<&CStr> {
    for (prefix, is_for_alpha) in [
        (&b"color:"[..], false),
        (b"c:", false),
        (b"alpha:", true),
        (b"a:", true),
    ] {
        if let Some(name) = key.to_bytes_with_nul().strip_prefix(prefix) {
            return CStr::from_bytes_with_nul(name)
                .ok()
                .filter(|_| is_alpha == is_for_alpha);
        }
    }
    Some(key)
}

/// The value of an option, which is either one of the names or the number of one of them.
fn parse_enumeration(text: &CStr, values: &[(&CStr, u32)]) -> Option<u32> {
    // Like `strtol`, this accepts white space before the number.
    let number = text.to_str().ok().and_then(|text| {
        let text = text.trim_start_matches([' ', '\t', '\n', '\x0b', '\x0c', '\r']);
        text.parse::<i64>().ok()
    });
    let mut values = values.iter();
    let value = values.find(|(name, value)| match number {
        Some(number) => i64::from(*value) == number,
        None => *name == text,
    });
    value.map(|(_, value)| *value)
}

/// With the tuning for IQ, the steps become smaller when the quality increases, from 3 to 1. The
/// times are similar to those with SSIM at the same quality, and the files are a bit smaller.
#[rustfmt::skip]
static QUANTIZERS_FOR_IQ: [u8; 101] = [
    63, 63, 63, 62, 62, 62, 61, 61, 60, 60, 59, 59, 58, 58, 57, 57, 56, 56, 55, 55, 54, 54, 53, 53,
    52, 52, 51, 51, 50, 50, 49, 49, 48, 48, 47, 46, 46, 45, 45, 44, 43, 43, 42, 42, 41, 40, 40, 39,
    39, 38, 37, 37, 36, 36, 35, 34, 33, 33, 32, 31, 30, 30, 29, 28, 27, 27, 26, 25, 24, 24, 23, 22,
    21, 21, 20, 19, 18, 18, 17, 16, 15, 15, 14, 13, 12, 12, 11, 10, 9, 9, 8, 7, 6, 6, 5, 4, 3, 3,
    2, 1, 0,
];

/// `quality` is from 0 to 100. The quantizer zero is lossless.
fn quality_to_quantizer(quality: i32, is_tuned_for_iq: bool) -> i32 {
    if is_tuned_for_iq {
        QUANTIZERS_FOR_IQ[quality as usize].into()
    } else {
        ((100 - quality) * MAX_QUANTIZER + 50) / 100
    }
}

/// An image for libaom with the planes of `image`: either all of them, or only the one with
/// alpha.
///
/// The C code copies images with only one row or column, because of an error that libaom had
/// before version 3.1.3 (<https://crbug.com/aomedia/3113>).
fn frame(image: &Image, is_alpha: bool) -> Result<aom_image_t, ErrorCode> {
    let (format, bits_per_pixel) = match image.format {
        _ if is_alpha => (AOM_IMG_FMT_I420, 12),
        PixelFormat::Yuv444 => (AOM_IMG_FMT_I444, 24),
        PixelFormat::Yuv422 => (AOM_IMG_FMT_I422, 16),
        PixelFormat::Yuv420 | PixelFormat::Yuv400 => (AOM_IMG_FMT_I420, 12),
        PixelFormat::None => return Err(FAILED),
    };
    let sample_bytes = image.sample_bytes() as u32;
    let (shift_x, shift_y) = match is_alpha {
        true => (1, 1),
        false => image.chroma_shift(),
    };
    // SAFETY: zeros are valid for an image without planes.
    let mut frame: aom_image_t = unsafe { mem::zeroed() };
    frame.fmt = match sample_bytes {
        1 => format,
        _ => format | AOM_IMG_FMT_HIGHBITDEPTH,
    };
    frame.bit_depth = 8 * sample_bytes;
    frame.bps = bits_per_pixel * sample_bytes as i32;
    (frame.w, frame.h) = image.size();
    (frame.d_w, frame.d_h) = image.size();
    (frame.x_chroma_shift, frame.y_chroma_shift) = (shift_x, shift_y);
    let channels: &[Channel] = match image.format {
        _ if is_alpha => &[Channel::A],
        PixelFormat::Yuv400 => &[Channel::Y],
        _ => &[Channel::Y, Channel::U, Channel::V],
    };
    for (index, channel) in channels.iter().enumerate() {
        let plane = image.plane(*channel).ok_or(ErrorCode::NoContent)?;
        // libaom only reads the planes.
        frame.planes[index] = plane.as_ptr().cast_mut();
        frame.stride[index] = plane.row_bytes() as i32;
    }
    Ok(frame)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_are_for_color_or_alpha_or_both() {
        for (key, color, alpha) in [
            (c"tune", Some(c"tune"), Some(c"tune")),
            (c"color:tune", Some(c"tune"), None),
            (c"c:tune", Some(c"tune"), None),
            (c"alpha:tune", None, Some(c"tune")),
            (c"a:tune", None, Some(c"tune")),
            (c"a:c:tune", None, Some(c"c:tune")),
            (c"a:", None, Some(c"")),
            (c"colortune", Some(c"colortune"), Some(c"colortune")),
        ] {
            assert_eq!(option_name(key, false), color);
            assert_eq!(option_name(key, true), alpha);
        }
    }

    #[test]
    fn values_have_a_name_or_a_number() {
        let values = [(c"cq", 2), (c"q", 3)];
        for (text, expected) in [
            (c"cq", Some(2)),
            (c"q", Some(3)),
            (c"3", Some(3)),
            (c" \t+2", Some(2)),
            (c"4", None),
            (c"-2", None),
            (c"2 ", None),
            (c"99999999999999999999", None),
            (c"Q", None),
            (c"", None),
        ] {
            assert_eq!(parse_enumeration(text, &values), expected, "{text:?}");
        }
    }

    #[test]
    fn only_the_highest_quality_is_lossless() {
        for is_tuned_for_iq in [false, true] {
            let quantizer = |quality| quality_to_quantizer(quality, is_tuned_for_iq);
            assert_eq!([quantizer(0), quantizer(100)], [63, 0]);
            assert!((0..100).all(|quality| quantizer(quality) >= quantizer(quality + 1)));
            assert_eq!(quantizer(99), 1);
        }
    }
}
