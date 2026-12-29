// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/codec_aom.c.

//! The encoder of libaom.
//!
//! The C code also has cases for older versions of libaom. They are not here, because this
//! library always has the same one.

use core::ffi::CStr;

use aom::{
    ColorRange, EncodeConfig, EncodeFlags, Encoder, EncoderControl, Frame, Packet, Packets,
    PixelFormat as AomPixelFormat, PlaneRef, RateControlMode, TuneMetric, Usage,
};

use super::Failure;
use crate::avif::{ErrorCode, QUALITY_LOSSLESS, SPEED_DEFAULT};
use crate::boxes::copy_bytes;
use crate::codec::{CodecOption, EncodedSample, ImageEncoder, ImageSettings};
use crate::colr::{ColorPrimaries, MatrixCoefficients, TransferCharacteristics, YuvRange};
use crate::diag::Diagnostics;
use crate::image::{ChromaSamplePosition, Image, PixelFormat};
use crate::plane::Channel;
use crate::utils::push;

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
    encoder: Encoder,
    configuration: EncodeConfig,
    is_tuned_for_iq: bool,
}

/// The metric for the quality, and what follows from it.
struct Tuning {
    /// `None` if an option or an earlier image has already chosen it
    metric: Option<TuneMetric>,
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
        session.encode(image, settings, self.layer, diag, output)?;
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
            let packets = session
                .encoder
                .flush(0, 1, EncodeFlags::NONE)
                .map_err(|err| Failure::new("aom_codec_encode() with img=NULL", err))
                .map_err(report_to(diag))?;
            if take_samples(packets, output)? == 0 {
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
        let encoder = Encoder::open(&configuration)
            .map_err(|err| Failure::new("aom_codec_enc_init()", err))
            .map_err(report_to(diag))?;
        let mut session = Self {
            encoder,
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
        let encoder = &mut self.encoder;
        // As in C, errors of these controls do not matter. A value that libaom does not know
        // can only be one for the colors, and this is also in the container.
        if has_constant_quality {
            let _ = encoder.set_control(EncoderControl::CqLevel(quantizer as u32));
        }
        if quantizer == 0 {
            let _ = encoder.set_control(EncoderControl::Lossless(true));
        }
        if settings.tile_rows_log2 != 0 {
            let _ = encoder.set_control(EncoderControl::TileRows(settings.tile_rows_log2 as u32));
        }
        if settings.tile_columns_log2 != 0 {
            let _ = encoder.set_control(EncoderControl::TileColumns(
                settings.tile_columns_log2 as u32,
            ));
        }
        let layer_count = settings.fixed.extra_layer_count + 1;
        if layer_count > 1 {
            encoder
                .set_control(EncoderControl::NumberSpatialLayers(layer_count as i32))
                .map_err(|err| {
                    Failure::new("aom_codec_control(AOME_SET_NUMBER_SPATIAL_LAYERS)", err)
                })?;
        }
        if let Some(cpu_used) = cpu_used(settings) {
            encoder
                .set_control(EncoderControl::CpuUsed(cpu_used))
                .map_err(|err| Failure::new("aom_codec_control(AOME_SET_CPUUSED)", err))?;
        }
        if settings.is_alpha {
            let _ = encoder.set_control(EncoderControl::ColorRange(ColorRange::Full));
        } else {
            let color = &image.color;
            if color.primaries != ColorPrimaries::UNSPECIFIED {
                let _ =
                    encoder.set_control(EncoderControl::ColorPrimaries(color.primaries.0.into()));
            }
            if color.transfer != TransferCharacteristics::UNSPECIFIED {
                let _ = encoder.set_control(EncoderControl::TransferCharacteristics(
                    color.transfer.0.into(),
                ));
            }
            if color.matrix != MatrixCoefficients::UNSPECIFIED {
                let _ =
                    encoder.set_control(EncoderControl::MatrixCoefficients(color.matrix.0.into()));
            }
            if image.chroma_sample_position != ChromaSamplePosition::Unknown {
                let _ = encoder.set_control(EncoderControl::ChromaSamplePosition(
                    image.chroma_sample_position.to_code().into(),
                ));
            }
            if color.range == YuvRange::Full {
                let _ = encoder.set_control(EncoderControl::ColorRange(ColorRange::Full));
            }
        }
        if self.configuration.usage() == Usage::AllIntra as u32 {
            // The filters are only useful for images that others refer to.
            let _ = encoder.set_control(EncoderControl::SkipPostprocFiltering(true));
        }
        match tuning.metric {
            Some(metric) => encoder
                .set_control(EncoderControl::Tuning(metric))
                .map_err(|err| Failure::new("aom_codec_control(AOME_SET_TUNING)", err)),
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
            self.encoder
                .set_config(&self.configuration)
                .map_err(|err| Failure::new("aom_codec_enc_config_set()", err))
                .map_err(report_to(diag))?;
        }
        // As in C, errors of these controls do not matter.
        if changes.tile_rows {
            let _ = self
                .encoder
                .set_control(EncoderControl::TileRows(settings.tile_rows_log2 as u32));
        }
        if changes.tile_columns {
            let _ = self.encoder.set_control(EncoderControl::TileColumns(
                settings.tile_columns_log2 as u32,
            ));
        }
        if changes.quality {
            if self.has_constant_quality() {
                let _ = self
                    .encoder
                    .set_control(EncoderControl::CqLevel(quantizer as u32));
            }
            let _ = self
                .encoder
                .set_control(EncoderControl::Lossless(quantizer == 0));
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
            self.encoder.set_option_cstr(name, value).map_err(|err| {
                let function = format!(
                    "aom_codec_set_option(\"{}\", \"{}\")",
                    name.to_string_lossy(),
                    value.to_string_lossy()
                );
                diag.report(Failure::new(&function, err).message);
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
        output: &mut Vec<EncodedSample>,
    ) -> Result<(), ErrorCode> {
        if settings.fixed.extra_layer_count > 0 {
            let _ = self
                .encoder
                .set_control(EncoderControl::SpatialLayerId(layer as i32));
        }
        let mut flags = EncodeFlags::NONE;
        if settings.force_keyframe {
            flags |= EncodeFlags::FORCE_KEYFRAME;
        }
        if layer > 0 {
            // A layer only refers to the one before.
            flags |= EncodeFlags::NO_REF_GF
                | EncodeFlags::NO_REF_ARF
                | EncodeFlags::NO_REF_BWD
                | EncodeFlags::NO_REF_ARF2
                | EncodeFlags::NO_UPD_GF
                | EncodeFlags::NO_UPD_ARF;
        }
        let frame = frame(image, settings.is_alpha)?;
        let packets = self
            .encoder
            .encode(&frame, 0, 1, flags)
            .map_err(|err| Failure::new("aom_codec_encode()", err))
            .map_err(report_to(diag))?;
        take_samples(packets, output)?;
        Ok(())
    }
}

/// Copies the samples that are complete, and returns how many these are.
fn take_samples(
    mut packets: Packets<'_>,
    output: &mut Vec<EncodedSample>,
) -> Result<usize, ErrorCode> {
    let mut count = 0;
    while let Some(packet) = packets.next_packet() {
        let Packet::Frame(frame) = packet else {
            continue;
        };
        let sample = EncodedSample {
            data: copy_bytes(frame.data)?,
            is_sync: frame.flags.is_key(),
        };
        push(output, sample)?;
        count += 1;
    }
    Ok(count)
}

fn configuration(
    image: &Image,
    settings: &ImageSettings,
    usage: Usage,
    quantizer: i32,
    diag: &mut Diagnostics,
) -> Result<EncodeConfig, ErrorCode> {
    let mut configuration = EncodeConfig::default_for(usage).map_err(|err| {
        diag.report(format!(
            "aom_codec_enc_config_default() failed: {}",
            err.message()
        ));
        FAILED
    })?;
    let ImageSettings { fixed, .. } = settings;
    configuration.set_end_usage(match usage {
        Usage::Realtime => RateControlMode::Cbr,
        _ => RateControlMode::Q,
    });
    configuration.set_profile(match (image.depth, image.format) {
        (12, _) => 2,
        _ if settings.is_alpha => 0,
        (_, PixelFormat::Yuv444) => 1,
        (_, PixelFormat::Yuv422) => 2,
        _ => 0,
    });
    configuration
        .set_bit_depth(image.depth)
        .set_size(image.width, image.height);
    if settings.is_single {
        configuration.set_limit(1);
    }
    if usage != Usage::AllIntra && fixed.keyframe_interval > 0 {
        configuration.set_kf_max_dist(fixed.keyframe_interval as u32);
    }
    if fixed.extra_layer_count > 0 {
        configuration
            .set_limit(fixed.extra_layer_count + 1)
            // libaom returns the sample of a layer before it gets the next one.
            .set_lag_in_frames(0);
        if configuration.end_usage() == RateControlMode::Q {
            // Without offsets, each layer has the quality that the caller has set.
            configuration.set_use_fixed_qp_offsets(2);
        }
    }
    if settings.disable_lagged_output {
        configuration.set_lag_in_frames(0);
    }
    if fixed.max_threads > 1 {
        configuration.set_threads(fixed.max_threads.min(MAX_THREADS) as u32);
    }
    if settings.is_alpha || image.format == PixelFormat::Yuv400 {
        configuration.set_monochrome(true);
    }
    for (_, value) in options(settings).filter(|(name, _)| *name == c"end-usage") {
        let modes = [
            (c"vbr", RateControlMode::Vbr as u32),
            (c"cbr", RateControlMode::Cbr as u32),
            (c"cq", RateControlMode::Cq as u32),
            (c"q", RateControlMode::Q as u32),
        ];
        let parsed = parse_enumeration(value, &modes).ok_or_else(|| {
            let value = value.to_string_lossy();
            diag.report(format_args!("Invalid value for end-usage: {value}"));
            INVALID_OPTION
        })?;
        configuration.set_end_usage(match parsed {
            x if x == RateControlMode::Vbr as u32 => RateControlMode::Vbr,
            x if x == RateControlMode::Cbr as u32 => RateControlMode::Cbr,
            x if x == RateControlMode::Cq as u32 => RateControlMode::Cq,
            _ => RateControlMode::Q,
        });
    }
    set_quantizers(&mut configuration, quantizer);
    Ok(configuration)
}

fn has_constant_quality(configuration: &EncodeConfig) -> bool {
    matches!(
        configuration.end_usage(),
        RateControlMode::Cq | RateControlMode::Q
    )
}

/// Sets the range of quantizers. If the quality has no level, it depends on this range.
fn set_quantizers(configuration: &mut EncodeConfig, quantizer: i32) {
    let (min, max) = match quantizer {
        _ if has_constant_quality(configuration) => (0, MAX_QUANTIZER),
        0 => (0, 0),
        _ => ((quantizer - 4).max(0), (quantizer + 4).min(MAX_QUANTIZER)),
    };
    configuration.set_quantizer_range(min as u32, max as u32);
}

fn cpu_used(settings: &ImageSettings) -> Option<i32> {
    match settings.fixed.speed {
        SPEED_DEFAULT => None,
        speed => Some(speed.clamp(0, MAX_CPU_USED)),
    }
}

fn usage(settings: &ImageSettings) -> Usage {
    if settings.is_single {
        Usage::AllIntra
    } else if cpu_used(settings).is_some_and(|cpu_used| cpu_used >= 7) {
        Usage::Realtime
    } else {
        Usage::GoodQuality
    }
}

impl Tuning {
    fn for_first_image(image: &Image, settings: &ImageSettings, usage: Usage) -> Self {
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
        let is_still = usage == Usage::AllIntra || settings.fixed.extra_layer_count > 0;
        let metric = if settings.is_alpha {
            TuneMetric::Psnr
        } else if is_still && image.color.matrix != MatrixCoefficients::IDENTITY {
            TuneMetric::Iq
        } else {
            TuneMetric::Ssim
        };
        Self {
            metric: Some(metric),
            is_for_iq: metric == TuneMetric::Iq,
        }
    }
}

/// Whether the options choose the tuning for IQ. `None` if they do not choose any.
fn explicit_tuning(settings: &ImageSettings) -> Option<bool> {
    let (_, value) = options(settings)
        .filter(|(name, _)| *name == c"tune")
        .last()?;
    Some(parse_enumeration(value, &[(c"iq", TuneMetric::Iq as u32)]).is_some())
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
fn frame<'a>(image: &'a Image, is_alpha: bool) -> Result<Frame<'a>, ErrorCode> {
    let format = match image.format {
        _ if is_alpha => AomPixelFormat::I400,
        PixelFormat::Yuv444 => AomPixelFormat::I444,
        PixelFormat::Yuv422 => AomPixelFormat::I422,
        PixelFormat::Yuv420 => AomPixelFormat::I420,
        PixelFormat::Yuv400 => AomPixelFormat::I400,
        PixelFormat::None => return Err(FAILED),
    };
    let channels: &[Channel] = match format {
        AomPixelFormat::I400 if is_alpha => &[Channel::A],
        AomPixelFormat::I400 => &[Channel::Y],
        _ => &[Channel::Y, Channel::U, Channel::V],
    };
    let mut planes = [None, None, None];
    for (index, channel) in channels.iter().enumerate() {
        let plane = image.plane(*channel).ok_or(ErrorCode::NoContent)?;
        // SAFETY: `plane` borrows `image` for `'a`, all active samples in its
        // rows are initialized, and high-bit-depth planes are 2-byte aligned.
        planes[index] = Some(unsafe {
            PlaneRef::from_raw_parts(plane.as_ptr(), plane.row_bytes(), plane.byte_len())
        });
    }
    let (width, height) = image.size();
    Frame::from_planes(width, height, image.sample_bytes() > 1, format, planes).map_err(|_| FAILED)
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
