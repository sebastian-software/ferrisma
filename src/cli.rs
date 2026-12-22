//! The command-line front end, using exactly the same graph and executor as
//! the Rust API. It lives in the library so that encoder adapters outside
//! this crate (ADR-0024) can ship the same command with their backend.

use std::error::Error;
use std::fmt;
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::ExitCode;
use std::str::FromStr;

use crate::pipeline::{
    AvifDecoder, AvifOptions, BitDepth, ChromaSubsampling, CodecMemoryEstimate, CompositeGravity,
    CompositeLayer, CompositeSource, Crop, DecodeScaling, EncoderBackend, ExecutionPath,
    ExtendBackground, ExtendOptions, FlattenOptions, HdrOutputReport, HdrPolicy, HdrPrimaries,
    HdrToneMapOptions, HdrToneMappingReport, HdrTransfer, HlgReferenceMode, ImageFormat,
    InputProfilePolicy, JpegOptions, JpegScanMode, JpegXlLossless, JpegXlLossy, JpegXlOptions,
    KernelLevel, KernelLevelReason, MetadataPolicy, NativeYuvPolicy, Output, OutputFormat,
    OutputGeometry, OutputSettings, PngCompression, PngFilter, PngOptions, PreservedMetadata,
    ProcessingError, ProcessingErrorKind, RefusalReason, ResizeFilter, ResizeFit, ResizeOptions,
    Rotation, SharpenOptions, Threads, ToneMapOperator, TransformOptions, WebpLossless,
    WebpOptions, WorkingPrecision, transcode, transcode_with,
};

pub(crate) mod destination;

/// A wrong command line: an unknown, repeated or contradictory flag, a
/// missing or unsupported positional argument, or a value that does not
/// parse. The command exits with status 2 for it (since 2026-11-16).
#[derive(Debug)]
struct Usage(String);

impl fmt::Display for Usage {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl Error for Usage {}

/// Mark `error` as a usage error, keeping its message.
fn usage(error: impl fmt::Display) -> Box<dyn Error> {
    Box::new(Usage(error.to_string()))
}

/// Parse the value of `option` after `prefix`, naming the flag when it does
/// not parse.
fn parse_value<T: FromStr>(option: &str, prefix: &str) -> Result<T, Box<dyn Error>>
where
    T::Err: fmt::Display,
{
    option[prefix.len()..]
        .parse()
        .map_err(|error| format!("invalid value in {option}: {error}").into())
}

#[derive(Debug)]
enum ReadInputError {
    LimitExceeded { limit: usize },
    Io(io::Error),
}

// Bound the stream itself: file metadata can be absent or change after opening.
fn read_input(mut reader: impl Read, limit: usize) -> Result<Vec<u8>, ReadInputError> {
    let mut data = Vec::new();
    reader
        .by_ref()
        .take(limit as u64)
        .read_to_end(&mut data)
        .map_err(ReadInputError::Io)?;
    let mut sentinel = [0];
    match reader.read_exact(&mut sentinel) {
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => Ok(data),
        Err(error) => Err(ReadInputError::Io(error)),
        Ok(()) => Err(ReadInputError::LimitExceeded { limit }),
    }
}

fn parse_format(path: &Path) -> Result<ImageFormat, Box<dyn Error>> {
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match extension.as_str() {
        "jpg" | "jpeg" => Ok(ImageFormat::Jpeg),
        "webp" => Ok(ImageFormat::WebP),
        "png" => Ok(ImageFormat::Png),
        "jxl" => Ok(ImageFormat::JpegXl),
        "avif" => Ok(ImageFormat::Avif),
        _ => Err(usage(
            "unsupported input file extension; expected .jpg, .jpeg, .webp, .png, .jxl or .avif",
        )),
    }
}

fn parse_output_format(path: &Path) -> Result<OutputFormat, Box<dyn Error>> {
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match extension.as_str() {
        "avif" => Ok(OutputFormat::Avif),
        "webp" => Ok(OutputFormat::WebP),
        "png" => Ok(OutputFormat::Png),
        "jpg" | "jpeg" => Ok(OutputFormat::Jpeg),
        // Lossy d1.0 by default, or --jxl-distance / --jxl-lossless;
        // requires the jpeg-xl-write feature (ADR-0039).
        "jxl" => Ok(OutputFormat::JpegXl),
        _ => Err(usage(
            "output must have a .avif, .webp, .png, .jpg, .jpeg or .jxl extension",
        )),
    }
}

fn parse_crop(value: &str) -> Result<Crop, Box<dyn Error>> {
    let parts: Vec<u32> = value
        .split(',')
        .map(str::parse)
        .collect::<Result<_, _>>()
        .map_err(|error| format!("invalid value in --crop={value}: {error}"))?;
    let [x, y, width, height] = parts[..] else {
        return Err("crop must be x,y,width,height".into());
    };
    Ok(Crop::new(x, y, width, height))
}

fn parse_extend(value: &str) -> Result<(u32, u32, u32, u32), Box<dyn Error>> {
    let parts: Vec<u32> = value
        .split(',')
        .map(str::parse)
        .collect::<Result<_, _>>()
        .map_err(|error| format!("invalid value in --extend={value}: {error}"))?;
    match parts[..] {
        [all] => Ok((all, all, all, all)),
        [top, right, bottom, left] => Ok((top, right, bottom, left)),
        _ => Err("--extend must be <all> or <top,right,bottom,left>".into()),
    }
}

fn parse_extend_background(value: &str) -> Result<ExtendBackground, Box<dyn Error>> {
    match value {
        "edge" => Ok(ExtendBackground::Edge),
        "transparent" => Ok(ExtendBackground::transparent()),
        "black" => Ok(ExtendBackground::black()),
        "white" => Ok(ExtendBackground::white()),
        s if s.starts_with('#') => {
            ExtendBackground::from_hex(s).map_err(|error| error.to_string().into())
        }
        _ => Err(format!(
            "invalid value in --extend-background={value}: expected #rgb, #rgba, #rrggbb, \
             #rrggbbaa, black, white, transparent, or edge"
        )
        .into()),
    }
}

/// Change the AVIF settings, or name the output the flag needs.
fn avif_setting(
    options: TransformOptions,
    option: &str,
    change: impl FnOnce(AvifOptions) -> Result<AvifOptions, Box<dyn Error>>,
) -> Result<TransformOptions, Box<dyn Error>> {
    let OutputSettings::Avif(avif) = options.output() else {
        return Err(format!("{} requires .avif output", flag_name(option)).into());
    };
    let avif = change(avif.clone())?;
    Ok(options.with_output(OutputSettings::Avif(avif)))
}

/// Change the WebP settings, or name the output the flag needs.
fn webp_setting(
    options: TransformOptions,
    option: &str,
    change: impl FnOnce(WebpOptions) -> Result<WebpOptions, Box<dyn Error>>,
) -> Result<TransformOptions, Box<dyn Error>> {
    let OutputSettings::WebP(webp) = options.output() else {
        return Err(format!("{} requires .webp output", flag_name(option)).into());
    };
    let webp = change(webp.clone())?;
    Ok(options.with_output(OutputSettings::WebP(webp)))
}

/// Change the PNG settings, or name the output the flag needs.
fn png_setting(
    options: TransformOptions,
    option: &str,
    change: impl FnOnce(PngOptions) -> Result<PngOptions, Box<dyn Error>>,
) -> Result<TransformOptions, Box<dyn Error>> {
    let OutputSettings::Png(png) = options.output() else {
        return Err(format!("{} requires .png output", flag_name(option)).into());
    };
    let png = change(png.clone())?;
    Ok(options.with_output(OutputSettings::Png(png)))
}

/// Change the JPEG settings, or name the output the flag needs.
fn jpeg_setting(
    options: TransformOptions,
    option: &str,
    change: impl FnOnce(JpegOptions) -> Result<JpegOptions, Box<dyn Error>>,
) -> Result<TransformOptions, Box<dyn Error>> {
    let OutputSettings::Jpeg(jpeg) = options.output() else {
        return Err(format!("{} requires .jpg/.jpeg output", flag_name(option)).into());
    };
    let jpeg = change(jpeg.clone())?;
    Ok(options.with_output(OutputSettings::Jpeg(jpeg)))
}

/// Change the JPEG XL settings, or name the output the flag needs.
fn jpeg_xl_setting(
    options: TransformOptions,
    option: &str,
    change: impl FnOnce(JpegXlOptions) -> Result<JpegXlOptions, Box<dyn Error>>,
) -> Result<TransformOptions, Box<dyn Error>> {
    let OutputSettings::JpegXl(jpeg_xl) = options.output() else {
        return Err(format!("{} requires .jxl output", flag_name(option)).into());
    };
    let jpeg_xl = change(jpeg_xl.clone())?;
    Ok(options.with_output(OutputSettings::JpegXl(jpeg_xl)))
}

/// A thread flag: 0 for automatic (the command line's spelling, unchanged
/// since before 2026-11-16), or a count.
fn threads(option: &str, prefix: &str) -> Result<Threads, Box<dyn Error>> {
    let count: usize = parse_value(option, prefix)?;
    Ok(std::num::NonZeroUsize::new(count).map_or(Threads::Automatic, Threads::Count))
}

/// Megabytes (MiB) of a size flag in bytes.
fn mebibytes(option: &str, prefix: &str, overflow: &str) -> Result<usize, Box<dyn Error>> {
    let megabytes: usize = parse_value(option, prefix)?;
    Ok(megabytes.checked_mul(1024 * 1024).ok_or(overflow)?)
}

/// Change the HDR tone-mapping options; `--hdr=tonemap` presence is enforced
/// by [`validate_hdr_flags`] so sub-flags may appear in any order.
fn hdr_tonemap_setting(
    options: TransformOptions,
    change: impl FnOnce(HdrToneMapOptions) -> Result<HdrToneMapOptions, Box<dyn Error>>,
) -> Result<TransformOptions, Box<dyn Error>> {
    let current = match options.hdr_policy() {
        HdrPolicy::ToneMapToSdr(opts) => opts,
        HdrPolicy::Refuse | HdrPolicy::Preserve => HdrToneMapOptions::default(),
    };
    let updated = change(current)?;
    Ok(options.with_hdr_policy(HdrPolicy::ToneMapToSdr(updated)))
}

/// Change the sharpening options; [`validate_sharpen_flags`] enforces that
/// `--sharpen-threshold=` is paired with `--sharpen`, `--sharpen-sigma=`, or
/// `--sharpen-amount=`.
fn sharpen_setting(
    options: TransformOptions,
    change: impl FnOnce(SharpenOptions) -> Result<SharpenOptions, Box<dyn Error>>,
) -> Result<TransformOptions, Box<dyn Error>> {
    let current = options.sharpen().unwrap_or_default();
    let updated = change(current)?;
    Ok(options.with_sharpen(Some(updated)))
}

/// Update the single CLI composite layer in any flag order;
/// [`validate_composite_flags`] enforces that `--composite-gravity=`,
/// `--composite-offset=`, and `--composite-opacity=` are paired with
/// `--composite=<path>`.
fn composite_setting(
    options: TransformOptions,
    change: impl FnOnce(CompositeLayer) -> Result<CompositeLayer, Box<dyn Error>>,
) -> Result<TransformOptions, Box<dyn Error>> {
    let current = options
        .composites()
        .first()
        .cloned()
        .unwrap_or_else(|| CompositeLayer::new(CompositeSource::path("")));
    let updated = change(current)?;
    Ok(options.with_composites([updated]))
}

fn parse_composite_gravity(value: &str) -> Result<CompositeGravity, Box<dyn Error>> {
    match value {
        "top-left" => Ok(CompositeGravity::TopLeft),
        "top" => Ok(CompositeGravity::Top),
        "top-right" => Ok(CompositeGravity::TopRight),
        "left" => Ok(CompositeGravity::Left),
        "center" => Ok(CompositeGravity::Center),
        "right" => Ok(CompositeGravity::Right),
        "bottom-left" => Ok(CompositeGravity::BottomLeft),
        "bottom" => Ok(CompositeGravity::Bottom),
        "bottom-right" => Ok(CompositeGravity::BottomRight),
        _ => Err(format!(
            "invalid value in --composite-gravity={value}: expected top-left, top, top-right, left, center, right, bottom-left, bottom, or bottom-right"
        )
        .into()),
    }
}

fn parse_composite_offset(value: &str) -> Result<(i32, i32), Box<dyn Error>> {
    let parts: Vec<i32> = value
        .split(',')
        .map(str::parse)
        .collect::<Result<_, _>>()
        .map_err(|error| format!("invalid value in --composite-offset={value}: {error}"))?;
    let [x, y] = parts[..] else {
        return Err("composite offset must be X,Y".into());
    };
    Ok((x, y))
}

/// Change the canvas extend options; [`validate_extend_flags`] enforces that
/// `--extend-background=` is paired with `--extend=`.
fn extend_setting(
    options: TransformOptions,
    change: impl FnOnce(ExtendOptions) -> Result<ExtendOptions, Box<dyn Error>>,
) -> Result<TransformOptions, Box<dyn Error>> {
    let current = options.extend().unwrap_or_default();
    let updated = change(current)?;
    Ok(options.with_extend(Some(updated)))
}

/// Apply one `--flag` or `--flag=value` to the options.
#[allow(clippy::too_many_lines)] // One flat match keeps every flag visible.
fn apply_option(
    options: TransformOptions,
    option: &str,
) -> Result<TransformOptions, Box<dyn Error>> {
    Ok(match option {
        "--assume-srgb" => options.with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing),
        "--use-rendered-icc" => options.with_profile_policy(InputProfilePolicy::UseRenderedIcc),
        "--hdr=refuse" => options.with_hdr_policy(HdrPolicy::Refuse),
        "--hdr=preserve" => options.with_hdr_policy(HdrPolicy::Preserve),
        "--hdr=tonemap" => match options.hdr_policy() {
            HdrPolicy::ToneMapToSdr(_) => options,
            HdrPolicy::Refuse | HdrPolicy::Preserve => {
                options.with_hdr_policy(HdrPolicy::ToneMapToSdr(HdrToneMapOptions::default()))
            }
        },
        "--hdr-operator=bt2408" => hdr_tonemap_setting(options, |hdr| {
            Ok(hdr.with_operator(ToneMapOperator::Bt2408Eetf))
        })?,
        "--hdr-operator=reinhard" => hdr_tonemap_setting(options, |hdr| {
            Ok(hdr.with_operator(ToneMapOperator::Reinhard))
        })?,
        "--hdr-operator=hable" => {
            hdr_tonemap_setting(options, |hdr| Ok(hdr.with_operator(ToneMapOperator::Hable)))?
        }
        "--hdr-hlg-mode=display" => hdr_tonemap_setting(options, |hdr| {
            Ok(hdr.with_hlg_mode(HlgReferenceMode::DisplayReferred))
        })?,
        "--hdr-hlg-mode=scene" => hdr_tonemap_setting(options, |hdr| {
            Ok(hdr.with_hlg_mode(HlgReferenceMode::SceneReferred))
        })?,
        option if option.starts_with("--hdr-reference-white=") => {
            hdr_tonemap_setting(options, |hdr| {
                Ok(hdr.with_reference_white_nits(parse_value(option, "--hdr-reference-white=")?))
            })?
        }
        option if option.starts_with("--hdr-peak-nits=") => hdr_tonemap_setting(options, |hdr| {
            Ok(hdr.with_source_peak_nits(Some(parse_value(option, "--hdr-peak-nits=")?)))
        })?,
        "--jpeg-shrink-on-load" => options.with_decode_scaling(DecodeScaling::JpegHalf),
        "--metadata=drop" => options.with_metadata_policy(MetadataPolicy::DropAll),
        "--metadata=rights" => options.with_metadata_policy(MetadataPolicy::RightsOnly),
        "--metadata=safe" => options.with_metadata_policy(MetadataPolicy::KeepSafe),
        "--native-yuv=disabled" => options.with_native_yuv_policy(NativeYuvPolicy::Disabled),
        "--native-yuv=strict" => options.with_native_yuv_policy(NativeYuvPolicy::GammaDomainStrict),
        "--native-yuv=fallback" => {
            options.with_native_yuv_policy(NativeYuvPolicy::GammaDomainOrFallback)
        }
        "--filter=area" => options.with_filter(ResizeFilter::Area),
        "--filter=lanczos3" => options.with_filter(ResizeFilter::Lanczos3),
        "--sharpen" => match options.sharpen() {
            Some(_) => options,
            None => options.with_sharpen(Some(SharpenOptions::default())),
        },
        option if option.starts_with("--sharpen-sigma=") => sharpen_setting(options, |sharpen| {
            Ok(sharpen.with_sigma(parse_sharpen_f64_in_range(
                option,
                "--sharpen-sigma=",
                0.3,
                true,
                10.0,
            )?))
        })?,
        option if option.starts_with("--sharpen-amount=") => sharpen_setting(options, |sharpen| {
            Ok(sharpen.with_amount(parse_sharpen_f64_in_range(
                option,
                "--sharpen-amount=",
                0.0,
                false,
                5.0,
            )?))
        })?,
        option if option.starts_with("--sharpen-threshold=") => {
            sharpen_setting(options, |sharpen| {
                Ok(sharpen.with_threshold(parse_sharpen_f64_in_range(
                    option,
                    "--sharpen-threshold=",
                    0.0,
                    true,
                    1.0,
                )?))
            })?
        }
        option if option.starts_with("--flatten=") => {
            let raw = &option["--flatten=".len()..];
            let flatten = FlattenOptions::parse_cli_color(raw)?;
            options.with_flatten(Some(flatten))
        }
        option if option.starts_with("--composite=") => {
            let path = &option["--composite=".len()..];
            if path.is_empty() {
                return Err("--composite requires a non-empty overlay file path".into());
            }
            let format = parse_format(Path::new(path))?;
            composite_setting(options, |layer| {
                Ok(layer.with_source(CompositeSource::path_with_format(path, format)))
            })?
        }
        option if option.starts_with("--composite-gravity=") => {
            let gravity = parse_composite_gravity(&option["--composite-gravity=".len()..])?;
            composite_setting(options, |layer| Ok(layer.with_gravity(gravity)))?
        }
        option if option.starts_with("--composite-offset=") => {
            let (x, y) = parse_composite_offset(&option["--composite-offset=".len()..])?;
            composite_setting(options, |layer| Ok(layer.with_offset(x, y)))?
        }
        option if option.starts_with("--composite-opacity=") => {
            let opacity =
                parse_sharpen_f64_in_range(option, "--composite-opacity=", 0.0, true, 1.0)?;
            composite_setting(options, |layer| Ok(layer.with_opacity(opacity)))?
        }
        option if option.starts_with("--extend=") => {
            let (top, right, bottom, left) = parse_extend(&option["--extend=".len()..])?;
            extend_setting(options, |extend| {
                Ok(extend
                    .with_top(top)
                    .with_right(right)
                    .with_bottom(bottom)
                    .with_left(left))
            })?
        }
        option if option.starts_with("--extend-background=") => {
            let background = parse_extend_background(&option["--extend-background=".len()..])?;
            extend_setting(options, |extend| Ok(extend.with_background(background)))?
        }
        "--fit=inside" => apply_fit(options, ResizeFit::Inside),
        "--fit=cover" => apply_fit(options, ResizeFit::Cover),
        "--fit=fill" => apply_fit(options, ResizeFit::Fill),
        "--reference" => options.with_precision(WorkingPrecision::F64Reference),
        // The format-independent looking encoder flags were removed on
        // 2026-11-15: each output has its encoder's own flags (ADR-0043 D4).
        option
            if ["--quality=", "--speed=", "--chroma="]
                .iter()
                .any(|removed| option.starts_with(removed)) =>
        {
            return Err(format!(
                "unknown option: {option} (removed on 2026-11-15; encoder settings are per \
                 format: --avif-quality=, --avif-speed=, --avif-chroma=, --webp-quality=, \
                 --webp-method=, --jxl-distance=)"
            )
            .into());
        }
        // The AV1 decoder of AVIF input (since 2026-11-22): dav1d by
        // default, libaom as the selectable reference.
        "--avif-decoder=dav1d" => options.with_avif_decoder(AvifDecoder::Dav1d),
        "--avif-decoder=libaom" => options.with_avif_decoder(AvifDecoder::Libaom),
        "--kernel-level=scalar" => options.with_kernel_level_ceiling(Some(KernelLevel::Scalar)),
        "--kernel-level=neon" => options.with_kernel_level_ceiling(Some(KernelLevel::Neon)),
        "--kernel-level=avx2" => options.with_kernel_level_ceiling(Some(KernelLevel::Avx2)),
        "--kernel-level=avx512" => options.with_kernel_level_ceiling(Some(KernelLevel::Avx512)),
        option if option.starts_with("--avif-quality=") => avif_setting(options, option, |avif| {
            Ok(avif.with_quality(parse_value(option, "--avif-quality=")?))
        })?,
        option if option.starts_with("--avif-alpha-quality=") => {
            avif_setting(options, option, |avif| {
                Ok(avif.with_alpha_quality(parse_value(option, "--avif-alpha-quality=")?))
            })?
        }
        option if option.starts_with("--avif-speed=") => avif_setting(options, option, |avif| {
            Ok(avif.with_speed(parse_value(option, "--avif-speed=")?))
        })?,
        // Without the flag the depth follows the input; the engine refuses
        // a depth other than 8, 10 or 12 before decoding.
        option if option.starts_with("--avif-depth=") => avif_setting(options, option, |avif| {
            Ok(avif.with_depth(BitDepth::Exact(parse_value(option, "--avif-depth=")?)))
        })?,
        "--avif-chroma=444" => avif_setting(options, option, |avif| {
            Ok(avif.with_chroma(ChromaSubsampling::Yuv444))
        })?,
        "--avif-chroma=422" => avif_setting(options, option, |avif| {
            Ok(avif.with_chroma(ChromaSubsampling::Yuv422))
        })?,
        "--avif-chroma=420" => avif_setting(options, option, |avif| {
            Ok(avif.with_chroma(ChromaSubsampling::Yuv420))
        })?,
        // Another chroma value is unknown, after the output check.
        option if flag_name(option) == "--avif-chroma" => avif_setting(options, option, |_| {
            Err(format!("unknown option: {option}").into())
        })?,
        "--webp-lossless" => webp_setting(options, option, |webp| {
            Ok(match webp {
                WebpOptions::Lossless(_) => webp,
                _ => WebpOptions::Lossless(WebpLossless::new(4)),
            })
        })?,
        option if option.starts_with("--webp-level=") => webp_setting(options, option, |_| {
            Ok(WebpOptions::Lossless(WebpLossless::new(parse_value(
                option,
                "--webp-level=",
            )?)))
        })?,
        // Lossy-only settings; `refuse_exclusive_flags` has already refused
        // them beside the lossless flags.
        option if option.starts_with("--webp-quality=") => webp_setting(options, option, |webp| {
            Ok(match webp {
                WebpOptions::Lossy(lossy) => {
                    WebpOptions::Lossy(lossy.with_quality(parse_value(option, "--webp-quality=")?))
                }
                other => other,
            })
        })?,
        option if option.starts_with("--webp-method=") => webp_setting(options, option, |webp| {
            Ok(match webp {
                WebpOptions::Lossy(lossy) => {
                    WebpOptions::Lossy(lossy.with_method(parse_value(option, "--webp-method=")?))
                }
                other => other,
            })
        })?,
        option if option.starts_with("--png-compression=") => {
            png_setting(options, option, |png| {
                let value = &option["--png-compression=".len()..];
                let compression = match value {
                    "fastest" => PngCompression::Fastest,
                    "fast" => PngCompression::Fast,
                    "balanced" => PngCompression::Balanced,
                    "best" => PngCompression::Best,
                    other => {
                        let level: u8 = other.parse().ok().filter(|&n| n <= 9).ok_or_else(|| {
                        format!(
                            "invalid value in {option}: expected fastest, fast, balanced, best, or 0..=9"
                        )
                    })?;
                        PngCompression::Level(level)
                    }
                };
                Ok(png.with_compression(compression))
            })?
        }
        option if option.starts_with("--png-filter=") => png_setting(options, option, |png| {
            let filter = match &option["--png-filter=".len()..] {
                "adaptive" => PngFilter::Adaptive,
                "none" => PngFilter::None,
                "sub" => PngFilter::Sub,
                "up" => PngFilter::Up,
                "average" => PngFilter::Average,
                "paeth" => PngFilter::Paeth,
                _ => {
                    return Err(format!(
                        "invalid value in {option}: expected adaptive, none, sub, up, average, or paeth"
                    )
                    .into());
                }
            };
            Ok(png.with_filter(filter))
        })?,
        option if option.starts_with("--png-depth=") => png_setting(options, option, |png| {
            Ok(png.with_depth(BitDepth::Exact(parse_value(option, "--png-depth=")?)))
        })?,
        option if option.starts_with("--jpeg-quality=") => jpeg_setting(options, option, |jpeg| {
            Ok(jpeg.with_quality(parse_value(option, "--jpeg-quality=")?))
        })?,
        "--jpeg-chroma=444" => jpeg_setting(options, option, |jpeg| {
            Ok(jpeg.with_chroma(ChromaSubsampling::Yuv444))
        })?,
        "--jpeg-chroma=422" => jpeg_setting(options, option, |jpeg| {
            Ok(jpeg.with_chroma(ChromaSubsampling::Yuv422))
        })?,
        "--jpeg-chroma=420" => jpeg_setting(options, option, |jpeg| {
            Ok(jpeg.with_chroma(ChromaSubsampling::Yuv420))
        })?,
        option if flag_name(option) == "--jpeg-chroma" => jpeg_setting(options, option, |_| {
            Err(format!("unknown option: {option}").into())
        })?,
        "--jpeg-progressive" => jpeg_setting(options, option, |jpeg| {
            Ok(jpeg.with_scan_mode(JpegScanMode::Progressive))
        })?,
        "--jpeg-baseline" => jpeg_setting(options, option, |jpeg| {
            Ok(jpeg.with_scan_mode(JpegScanMode::Baseline))
        })?,
        // A `--jxl-depth=` given before stays.
        "--jxl-lossless" => jpeg_xl_setting(options, option, |jpeg_xl| {
            Ok(JpegXlOptions::Lossless(
                JpegXlLossless::default().with_depth(jpeg_xl.depth()),
            ))
        })?,
        // Without the flag the depth follows the input; the engine refuses
        // a depth outside 8 to 16 before decoding.
        option if option.starts_with("--jxl-depth=") => {
            jpeg_xl_setting(options, option, |jpeg_xl| {
                Ok(jpeg_xl.with_depth(BitDepth::Exact(parse_value(option, "--jxl-depth=")?)))
            })?
        }
        // The range is checked by the transcode, before decoding.
        option if option.starts_with("--jxl-distance=") => {
            jpeg_xl_setting(options, option, |jpeg_xl| {
                Ok(JpegXlOptions::Lossy(
                    JpegXlLossy::default()
                        .with_distance(parse_value(option, "--jxl-distance=")?)
                        .with_depth(jpeg_xl.depth()),
                ))
            })?
        }
        option if option.starts_with("--max-output-mb=") => options.with_max_output_bytes(
            mebibytes(option, "--max-output-mb=", "encoded output limit overflow")?,
        ),
        option if option.starts_with("--transform-threads=") => {
            options.with_transform_threads(threads(option, "--transform-threads=")?)
        }
        option if option.starts_with("--encoder-threads=") => {
            options.with_encoder_threads(threads(option, "--encoder-threads=")?)
        }
        option if option.starts_with("--budget-mb=") => options.with_max_managed_bytes(mebibytes(
            option,
            "--budget-mb=",
            "memory budget overflow",
        )?),
        option if option.starts_with("--max-input-mb=") => options.with_max_input_bytes(mebibytes(
            option,
            "--max-input-mb=",
            "compressed input limit overflow",
        )?),
        option if option.starts_with("--max-input-mpx=") => {
            let megapixels: u64 = parse_value(option, "--max-input-mpx=")?;
            options.with_max_input_pixels(
                megapixels
                    .checked_mul(1_000_000)
                    .ok_or("decoded pixel limit overflow")?,
            )
        }
        option if option.starts_with("--crop=") => {
            options.with_crop(Some(parse_crop(&option[7..])?))
        }
        "--rotate=0" => options.with_rotation(Rotation::None),
        "--rotate=90" => options.with_rotation(Rotation::Deg90),
        "--rotate=180" => options.with_rotation(Rotation::Deg180),
        "--rotate=270" => options.with_rotation(Rotation::Deg270),
        option if option.starts_with("--rotate=") => {
            return Err(format!(
                "invalid value in {option}: expected 0, 90, 180, or 270 (clockwise degrees)"
            )
            .into());
        }
        "--flip" => options.with_flip(true),
        "--flop" => options.with_flop(true),
        _ => return Err(format!("unknown option: {option}").into()),
    })
}

/// The flag of one argument: `--name` of `--name=value`, or the switch.
fn flag_name(option: &str) -> &str {
    option.split_once('=').map_or(option, |(name, _)| name)
}

/// Apply `--fit=inside|cover|fill` to the positional `WIDTH HEIGHT` geometry
/// (ADR-0040 problem 15, owner decision 2026-12-08).
fn apply_fit(options: TransformOptions, fit: ResizeFit) -> TransformOptions {
    let geometry = match options.geometry() {
        OutputGeometry::Exact { width, height } => OutputGeometry::Resize(
            ResizeOptions::default()
                .with_width(*width)
                .with_height(*height)
                .with_fit(fit),
        ),
        OutputGeometry::Resize(resize) => OutputGeometry::Resize(resize.clone().with_fit(fit)),
    };
    options.with_geometry(geometry)
}

/// Flags that contradict each other. Giving both of a pair is an error
/// that names the two flags; neither takes precedence (owner decision of
/// 2026-11-15, ADR-0042). Lossless WebP has no quality or method of its
/// own: its level sets both.
const EXCLUSIVE_FLAGS: &[(&str, &str)] = &[
    ("--assume-srgb", "--use-rendered-icc"),
    ("--jxl-lossless", "--jxl-distance"),
    ("--jpeg-progressive", "--jpeg-baseline"),
    ("--webp-lossless", "--webp-quality"),
    ("--webp-lossless", "--webp-method"),
    ("--webp-level", "--webp-quality"),
    ("--webp-level", "--webp-method"),
];

/// Refuse the first pair of [`EXCLUSIVE_FLAGS`] that `options` contains,
/// before any flag is applied.
fn refuse_exclusive_flags(options: &[String]) -> Result<(), Box<dyn Error>> {
    let given = |flag: &str| options.iter().any(|option| flag_name(option) == flag);
    match EXCLUSIVE_FLAGS
        .iter()
        .find(|(first, second)| given(first) && given(second))
    {
        Some((first, second)) => Err(format!("{first} and {second} are mutually exclusive").into()),
        None => Ok(()),
    }
}

/// Refuse HDR tone-mapping sub-flags when `--hdr=tonemap` was not passed
/// (ADR-0042: options without effect are rejected before reading input).
fn validate_hdr_flags(options: &[String]) -> Result<(), Box<dyn Error>> {
    let tonemap_enabled = options.iter().any(|opt| opt == "--hdr=tonemap");
    if tonemap_enabled {
        return Ok(());
    }
    for sub_flag in [
        "--hdr-operator",
        "--hdr-reference-white",
        "--hdr-peak-nits",
        "--hdr-hlg-mode",
    ] {
        if options.iter().any(|opt| flag_name(opt) == sub_flag) {
            return Err(format!("{sub_flag} requires --hdr=tonemap").into());
        }
    }
    Ok(())
}

/// Refuse `--sharpen-threshold=` when sharpening was not enabled by
/// `--sharpen`, `--sharpen-sigma=`, or `--sharpen-amount=` (ADR-0042).
fn validate_sharpen_flags(options: &[String]) -> Result<(), Box<dyn Error>> {
    let has_threshold = options
        .iter()
        .any(|opt| flag_name(opt) == "--sharpen-threshold");
    if !has_threshold {
        return Ok(());
    }
    let enabled = options.iter().any(|opt| {
        matches!(
            flag_name(opt),
            "--sharpen" | "--sharpen-sigma" | "--sharpen-amount"
        )
    });
    if !enabled {
        return Err(
            "--sharpen-threshold requires --sharpen, --sharpen-sigma, or --sharpen-amount".into(),
        );
    }
    Ok(())
}

/// Refuse `--composite-gravity=`, `--composite-offset=`, or
/// `--composite-opacity=` when `--composite=<path>` was not passed (ADR-0042).
fn validate_composite_flags(options: &[String]) -> Result<(), Box<dyn Error>> {
    let has_composite = options.iter().any(|opt| flag_name(opt) == "--composite");
    if has_composite {
        return Ok(());
    }
    for sub_flag in [
        "--composite-gravity",
        "--composite-offset",
        "--composite-opacity",
    ] {
        if options.iter().any(|opt| flag_name(opt) == sub_flag) {
            return Err(format!("{sub_flag} requires --composite=<path>").into());
        }
    }
    Ok(())
}

/// Refuse `--extend-background=` when `--extend=` was not passed (ADR-0042).
fn validate_extend_flags(options: &[String]) -> Result<(), Box<dyn Error>> {
    let has_background = options
        .iter()
        .any(|opt| flag_name(opt) == "--extend-background");
    if !has_background {
        return Ok(());
    }
    let has_extend = options.iter().any(|opt| flag_name(opt) == "--extend");
    if !has_extend {
        return Err("--extend-background requires --extend".into());
    }
    Ok(())
}

/// Parse a CLI sharpening decimal in `f64` and validate bounds before
/// narrowing to `f32`, so out-of-range decimals that would round back into
/// bounds in `f32` (such as `5.00000001` or `10.0000001`) or underflow to
/// `0.0_f32` (`1e-50`) are rejected with exit code 2 before opening input.
fn parse_sharpen_f64_in_range(
    option: &str,
    prefix: &str,
    min: f64,
    min_inclusive: bool,
    max: f64,
) -> Result<f32, Box<dyn Error>> {
    let raw: f64 = parse_value(option, prefix)?;
    let in_f64 =
        raw.is_finite() && if min_inclusive { raw >= min } else { raw > min } && raw <= max;
    if !in_f64 {
        return Err(format!("invalid value in {option}: out of range").into());
    }
    #[allow(clippy::cast_possible_truncation)]
    let narrowed = raw as f32;
    #[allow(clippy::cast_possible_truncation)]
    let min_f32 = min as f32;
    #[allow(clippy::cast_possible_truncation)]
    let max_f32 = max as f32;
    let in_f32 = narrowed.is_finite()
        && if min_inclusive {
            narrowed >= min_f32
        } else {
            narrowed > min_f32
        }
        && narrowed <= max_f32;
    if !in_f32 {
        return Err(format!("invalid value in {option}: out of range").into());
    }
    Ok(narrowed)
}

/// True when `--version` or `-V` appears after the program name. It takes
/// precedence over every other argument, and no input is read.
fn is_version_request(args: &[String]) -> bool {
    args.iter()
        .skip(1)
        .any(|arg| arg == "--version" || arg == "-V")
}

/// True when `--help` or `-h` appears after the program name (since
/// 2026-11-16). It takes precedence over every argument except the version
/// flags, and no input is read.
fn is_help_request(args: &[String]) -> bool {
    args.iter()
        .skip(1)
        .any(|arg| arg == "--help" || arg == "-h")
}

/// The usage text for `--help` (standard output) and for missing
/// positional arguments (standard error).
fn usage_text(args: &[String]) -> String {
    let program = args
        .first()
        .and_then(|path| Path::new(path).file_name())
        .and_then(|name| name.to_str())
        .unwrap_or("ferrisma");
    format!(
        "usage: {program} --version|-V\n       {program} --help|-h\n       {program} input.jpg|input.webp|input.png|input.jxl|input.avif output.avif|output.webp|output.png|output.jpg|output.jxl WIDTH HEIGHT [--avif-quality=60 --avif-alpha-quality=60 (libavif 0-100) --avif-speed=6 (AOM cpu-used 0-10) --avif-depth=8|10|12 (default: the input's) --avif-chroma=444|422|420] [--webp-quality=75 (libwebp 1-100) --webp-method=4 (libwebp 0-6)|--webp-lossless --webp-level=4 (libwebp 0-9)] [--png-compression=fastest|fast|balanced|best|0..9 --png-filter=adaptive|none|sub|up|average|paeth --png-depth=8|16 (default: follow input, promoting 9-16 to 16)] [--jpeg-quality=85 (1-100) --jpeg-chroma=420|422|444 --jpeg-baseline|--jpeg-progressive] [--jxl-distance=1.0 (0.05 to below 3.0)|--jxl-lossless] [--jxl-depth=8..16 (default: the input's)] [--assume-srgb|--use-rendered-icc] [--hdr=refuse|preserve|tonemap --hdr-operator=bt2408|reinhard|hable --hdr-reference-white=203 --hdr-peak-nits=1000 --hdr-hlg-mode=display|scene] [--metadata=drop|rights|safe] [--jpeg-shrink-on-load (half-resolution decode for eligible JPEG thumbnails)] [--native-yuv=disabled|strict|fallback (opt-in gamma-domain AVIF-to-AVIF native YUV path)] [--avif-decoder=dav1d|libaom (AVIF input; default dav1d)] [--filter=area|lanczos3] [--sharpen --sharpen-sigma=1.0 (0.3..=10.0) --sharpen-amount=0.5 ((0.0, 5.0]) --sharpen-threshold=0.0 (0.0..=1.0)] [--flatten=#RGB|RGB|#RRGGBB|RRGGBB|white|black] [--composite=<path> --composite-gravity=top-left|top|top-right|left|center|right|bottom-left|bottom|bottom-right --composite-offset=X,Y --composite-opacity=1.0 (0.0..=1.0)] [--extend=<all|top,right,bottom,left> --extend-background=<#rgb|#rgba|#rrggbb|#rrggbbaa|black|white|transparent|edge>] [--fit=inside|cover|fill] [--reference] [--kernel-level=scalar|neon|avx2|avx512] [--encoder-threads=1 (0 = all cores; WebP: above 1 turns on libwebp's thread level, at most 2 threads; PNG/JPEG: 1 thread; JPEG XL: parallel lossy tile analysis; lossless uses 1 thread)] [--transform-threads=0] [--max-output-mb=256] [--budget-mb=2048] [--max-input-mb=64] [--max-input-mpx=100] [--rotate=0|90|180|270] [--flip] [--flop] [--crop=x,y,w,h]\n       Each flag may be given once. Mutually exclusive: --assume-srgb and --use-rendered-icc; --jxl-lossless and --jxl-distance; --jpeg-progressive and --jpeg-baseline; --webp-lossless or --webp-level and --webp-quality or --webp-method. Defaults are the original tools' (avifenc, cwebp, cjxl).\n       Exit status: 0 success, 1 processing error, 2 usage error."
    )
}

/// The exit status for an error of [`run`]: 2 when the command line is
/// wrong, including a value the engine refuses as
/// [`ProcessingErrorKind::InvalidOptions`] (a setting outside its scale, a
/// zero size or limit, a crop outside the image); 1 for every processing
/// error: unreadable input or unwritable output, a refused, malformed or too
/// large input or output, an exhausted resource, a missing feature, an encoder
/// failure and an internal error (since 2026-11-16).
fn exit_status(error: &(dyn Error + 'static)) -> u8 {
    if error.is::<Usage>() {
        return 2;
    }
    match error
        .downcast_ref::<ProcessingError>()
        .map(ProcessingError::kind)
    {
        Some(ProcessingErrorKind::InvalidOptions) => 2,
        _ => 1,
    }
}

/// The name of an error kind on the `failure:` line. Lower-case and
/// hyphenated, owned by this function, so renaming a Rust variant cannot
/// change the command's output.
fn kind_name(kind: ProcessingErrorKind) -> &'static str {
    match kind {
        ProcessingErrorKind::InvalidOptions => "invalid-options",
        ProcessingErrorKind::InputLimitExceeded => "input-limit-exceeded",
        ProcessingErrorKind::FeatureDisabled => "feature-disabled",
        ProcessingErrorKind::MalformedInput => "malformed-input",
        ProcessingErrorKind::UnsupportedInput => "unsupported-input",
        ProcessingErrorKind::UnsupportedColor => "unsupported-color",
        ProcessingErrorKind::ResourceExhausted => "resource-exhausted",
        ProcessingErrorKind::OutputLimitExceeded => "output-limit-exceeded",
        ProcessingErrorKind::Cancelled => "cancelled",
        ProcessingErrorKind::EncodeFailed => "encode-failed",
        ProcessingErrorKind::Io => "io",
        ProcessingErrorKind::Internal => "internal",
    }
}

/// The name of a refusal reason on the `failure:` line, as [`kind_name`].
fn reason_name(reason: RefusalReason) -> &'static str {
    match reason {
        RefusalReason::Animation => "animation",
        RefusalReason::ColorSignalMissing => "color-signal-missing",
        RefusalReason::RenderedIccRequiresOptIn => "rendered-icc-requires-opt-in",
        RefusalReason::CicpBesideIcc => "cicp-beside-icc",
        RefusalReason::HdrTransfer => "hdr-transfer",
        RefusalReason::UnsupportedColorEncoding => "unsupported-color-encoding",
        RefusalReason::RenderedIccMissing => "rendered-icc-missing",
        RefusalReason::ContradictoryColorSignals => "contradictory-color-signals",
        RefusalReason::UnsupportedLayout => "unsupported-layout",
        RefusalReason::AlphaAssociation => "alpha-association",
        RefusalReason::GeometricTransform => "geometric-transform",
        RefusalReason::UnsupportedEssentialProperty => "unsupported-essential-property",
        RefusalReason::IccColorSpaceMismatch => "icc-color-space-mismatch",
        RefusalReason::ChromaPhaseRequiresResampling => "chroma-phase-requires-resampling",
        RefusalReason::NativeYuvPrecondition => "native-yuv-precondition",
        RefusalReason::UnsupportedOutputAlpha => "unsupported-output-alpha",
    }
}

/// The second error line for an error the engine returned, shaped like the
/// `report:` line: `failure: kind=<kind> reason=<reason or none>`.
fn failure_line(error: &ProcessingError) -> String {
    format!(
        "failure: kind={} reason={}",
        kind_name(error.kind()),
        error.refusal_reason().map_or("none", reason_name)
    )
}

/// Run the command as the `ferrisma` binary does and turn its result into
/// the process exit status (since 2026-11-16; experimental, like [`run`]).
/// An error is printed on standard error as one line `error: <message>`;
/// when the engine returned it, a second line `failure: kind=<kind>
/// reason=<reason or none>` names its kind and refusal reason in the
/// lower-case, hyphenated form of the `report:` line. Exit status 2 means
/// the command line is wrong, 1 any processing error; see [`run`].
#[doc(hidden)]
#[must_use]
pub fn main(args: &[String], backend: Option<&dyn EncoderBackend>) -> ExitCode {
    match run(args, backend) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("error: {error}");
            if let Some(error) = error.downcast_ref::<ProcessingError>() {
                eprintln!("{}", failure_line(error));
            }
            ExitCode::from(exit_status(&*error))
        }
    }
}

/// The `--version` report, one item per line: the package version, the
/// target, the compiled-in engine features and the build identity (the
/// `FERRISMA_BUILD_ID` set at compile time, or `unknown`).
fn version_text(build_id: Option<&str>) -> String {
    let features: Vec<&str> = [
        (cfg!(feature = "jpeg-read"), "jpeg-read"),
        (cfg!(feature = "jpeg-write"), "jpeg-write"),
        (cfg!(feature = "webp-read"), "webp-read"),
        (cfg!(feature = "webp-write"), "webp-write"),
        (cfg!(feature = "png-read"), "png-read"),
        (cfg!(feature = "png-write"), "png-write"),
        (cfg!(feature = "jpeg-xl-read"), "jpeg-xl-read"),
        (cfg!(feature = "jpeg-xl-write"), "jpeg-xl-write"),
        (cfg!(feature = "avif-read"), "avif-read"),
        (cfg!(feature = "avif-write"), "avif-write"),
        (cfg!(feature = "icc"), "icc"),
    ]
    .into_iter()
    .filter_map(|(enabled, name)| enabled.then_some(name))
    .collect();
    let features = if features.is_empty() {
        "none".to_owned()
    } else {
        features.join(", ")
    };
    let build = build_id.filter(|id| !id.is_empty()).unwrap_or("unknown");
    format!(
        "ferrisma {}\ntarget: {}-{}\nfeatures: {features}\nbuild: {build}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::ARCH,
        std::env::consts::OS,
    )
}

/// Run the command with `args` (the program name first), encoding with
/// `backend`, or with the built-in sink when it is `None`. Every encoder
/// flag reaches an external backend in its request (`--avif-depth=` too,
/// since 2026-11-15). `--version` and `--help` print to standard output and
/// return success; missing positional arguments print the usage to standard
/// error and return exit status 2. [`main`] prints a returned error and
/// chooses its exit status.
///
/// Encoded bytes are staged beside the resolved destination and published by
/// a single rename. A failed write leaves the previous destination in place.
/// Existing symbolic links must resolve to a writable regular file.
///
/// # Errors
/// Invalid arguments, unreadable input, unwritable output and every
/// transcode error (a [`ProcessingError`]).
#[doc(hidden)]
#[allow(clippy::too_many_lines)] // Argument handling and two report lines.
pub fn run(
    args: &[String],
    backend: Option<&dyn EncoderBackend>,
) -> Result<ExitCode, Box<dyn Error>> {
    if is_version_request(args) {
        println!("{}", version_text(option_env!("FERRISMA_BUILD_ID")));
        return Ok(ExitCode::SUCCESS);
    }
    if is_help_request(args) {
        println!("{}", usage_text(args));
        return Ok(ExitCode::SUCCESS);
    }
    if args.len() < 5 {
        eprintln!(
            "error: missing arguments; INPUT OUTPUT WIDTH HEIGHT are required\n{}",
            usage_text(args)
        );
        return Ok(ExitCode::from(2));
    }
    let input_path = Path::new(&args[1]);
    let output_path = Path::new(&args[2]);
    let output_format = parse_output_format(output_path)?;
    let dimension = |name: &str, value: &str| {
        value
            .parse::<u32>()
            .map_err(|error| usage(format!("invalid {name} {value:?}: {error}")))
    };
    let mut options = TransformOptions::new(OutputGeometry::Exact {
        width: dimension("WIDTH", &args[3])?,
        height: dimension("HEIGHT", &args[4])?,
    })
    .with_output(OutputSettings::default_for(output_format));
    refuse_exclusive_flags(&args[5..]).map_err(usage)?;
    validate_hdr_flags(&args[5..]).map_err(usage)?;
    validate_sharpen_flags(&args[5..]).map_err(usage)?;
    validate_composite_flags(&args[5..]).map_err(usage)?;
    validate_extend_flags(&args[5..]).map_err(usage)?;
    let mut given: Vec<&str> = Vec::new();
    for option in args.iter().skip(5) {
        options = apply_option(options, option).map_err(usage)?;
        // Owner decision of 2026-11-15 (ADR-0042): a repeated flag is an
        // error, never "the last one wins".
        let name = flag_name(option);
        if given.contains(&name) {
            return Err(usage(format!("{name} may only be given once")));
        }
        given.push(name);
    }
    let format = parse_format(input_path)?;
    if let Some(sharpen) = options.sharpen() {
        sharpen.validate()?;
    }
    if let Some(extend) = options.extend().filter(|ext| !ext.is_zero()) {
        extend
            .validate_padding_sums()
            .map_err(ProcessingError::from)?;
        match options.geometry() {
            OutputGeometry::Exact { width, height } => {
                let exact =
                    crate::geometry::Size::new(*width, *height).map_err(ProcessingError::from)?;
                extend.extended_size(exact).map_err(ProcessingError::from)?;
            }
            OutputGeometry::Resize(resize)
                if matches!(resize.fit(), ResizeFit::Fill | ResizeFit::Cover)
                    && !resize.without_enlargement() =>
            {
                if let (Some(width), Some(height)) = (resize.width(), resize.height()) {
                    let fixed =
                        crate::geometry::Size::new(width, height).map_err(ProcessingError::from)?;
                    extend.extended_size(fixed).map_err(ProcessingError::from)?;
                }
            }
            OutputGeometry::Resize(_) => {}
        }
    }
    if options.max_input_bytes() == 0 {
        return Err(Box::new(ProcessingError::new(
            ProcessingErrorKind::InvalidOptions,
            "input byte/pixel limits must be nonzero",
        )));
    }
    let file = std::fs::File::open(input_path)
        .map_err(|error| format!("cannot read {}: {error}", input_path.display()))?;
    let data = read_input(file, options.max_input_bytes()).map_err(|error| match error {
        ReadInputError::LimitExceeded { limit } => Box::new(ProcessingError::new(
            ProcessingErrorKind::InputLimitExceeded,
            format!("compressed input exceeds the {limit}-byte limit; increase --max-input-mb"),
        )) as Box<dyn Error>,
        ReadInputError::Io(error) => {
            format!("cannot read {}: {error}", input_path.display()).into()
        }
    })?;
    let output = match backend {
        None => transcode(&data, format, &options)?,
        Some(backend) => transcode_with(&data, format, &options, backend)?,
    };
    destination::replace(output_path, |file| file.write_all(&output.bytes))
        .map_err(|error| format!("cannot write {}: {error}", output_path.display()))?;
    println!(
        "Encoded {} bytes. Decoder requests: {}, known decoded full frames: {}, \
         peak engine-managed memory: {} bytes, encoder materialization: {} bytes.",
        output.bytes.len(),
        output.report.decoder_requests,
        output.report.decoder_full_frame_buffers,
        output.report.peak_managed_bytes,
        output.report.encoder_output_frame_bytes,
    );
    let timings = &output.report.timings;
    println!(
        "Timings: open {:.1} ms, decode {:.1} ms, transform {:.1} ms, encode {:.1} ms, total {:.1} ms.",
        timings.open.as_secs_f64() * 1e3,
        timings.decode.as_secs_f64() * 1e3,
        timings.transform.as_secs_f64() * 1e3,
        timings.encode.as_secs_f64() * 1e3,
        timings.total.as_secs_f64() * 1e3,
    );
    println!("{}", report_line(&output));
    // Decoder work uses rectangles `WxH+X+Y`. A `>=` count is a lower bound. `crop`
    // is in original display coordinates. `requested` uses upright decode
    // coordinates. `codec_request` and `codec_output` use the codec's frame.
    let work = &output.report.decoder_work;
    let rect = |r: Crop| format!("{}x{}+{}+{}", r.width(), r.height(), r.x(), r.y());
    println!(
        "decoder_work: crop={} requested={} codec_request={} codec_output={} overfetch_pixels={} \
         reconstructed_pixels={} entropy_rows={} delivered_rows={} wrapper_copied_bytes={} \
         decode_scaling_requested={} decode_scaling_achieved={}",
        rect(work.crop),
        rect(work.requested),
        rect(work.codec_request),
        rect(work.codec_output),
        work.overfetch_pixels,
        work_count_value(work.reconstructed_pixels),
        work_count_value(work.entropy_rows),
        work.delivered_rows,
        work.wrapper_copied_bytes,
        decode_scaling_name(work.decode_scaling_requested),
        decode_scaling_name(work.decode_scaling_achieved),
    );
    if output.report.opaque_decoder_memory || output.report.opaque_encoder_memory {
        eprintln!(
            "Note: codec-internal allocations (decoder: {}; encoder: {}) are unenforced estimates \
             and are not subject to this memory budget.",
            output.report.decoder_internal_memory, output.report.encoder_internal_memory,
        );
    }
    Ok(ExitCode::SUCCESS)
}

/// One stable `key=value` line for benchmark scripts. Values are integers,
/// except the precision, kernel level, the two backend names, the color
/// signal, the codec-internal memory estimate keys (integer or `opaque`, plus
/// their lowercase hyphenated basis/note) and `discarded` (the classes of
/// ADR-0042 D2, comma-separated in report order, or `none`); new keys are
/// added before `discarded`, which stays last (ADR-0040, ADR-0042).
/// `input_depth` and `depth` (since 2026-11-15) are the bits per sample read
/// and written. `decoder_internal_bytes`/`encoder_internal_bytes` (since
/// 2026-12-08, issue #48) report unenforced codec-internal estimates separately
/// from `peak_managed_bytes`. Every value taken from an enum comes from a name
/// function of this module (since 2026-11-16; `Debug` and the kernels crate's
/// `Display` before), so renaming a Rust variant cannot change the line. The
/// backend names are the report's strings, unchanged.
fn report_line(output: &Output) -> String {
    let report = &output.report;
    let timings = &report.timings;
    format!(
        "report: open_us={} decode_us={} transform_us={} encode_us={} total_us={} \
         output_bytes={} peak_managed_bytes={} encoder_frame_bytes={} orientation_buffer_bytes={} \
         decoder_requests={} decoder_full_frames={} precision={} encoder_threads={} kernel_level={} transform_threads={} \
         encoder={} decoder={} color_signal={} input_depth={} depth={} \
         decoder_internal_bytes={} decoder_internal_basis={} encoder_internal_bytes={} encoder_internal_basis={} \
         execution_path={} native_yuv_policy={} avoided_rgb_bytes={} hdr_policy={} hdr_tone_mapping={} hdr_output={} metadata_policy={} metadata_preserved={} sharpen={} flatten={} composites={} extend={} discarded={}",
        timings.open.as_micros(),
        timings.decode.as_micros(),
        timings.transform.as_micros(),
        timings.encode.as_micros(),
        timings.total.as_micros(),
        output.bytes.len(),
        report.peak_managed_bytes,
        report.encoder_output_frame_bytes,
        report.orientation_buffer_bytes,
        report.decoder_requests,
        report.decoder_full_frame_buffers,
        precision_name(report.working_precision),
        report.encoder_threads,
        kernel_level_value(report.kernel_level, report.kernel_level_reason),
        report.transform_threads,
        report.encoder_backend,
        report.decoder_backend,
        color_signal_name(report.color_signal),
        report.input_depth,
        report.output_depth,
        estimate_bytes_value(report.decoder_internal_memory),
        estimate_basis_value(report.decoder_internal_memory),
        estimate_bytes_value(report.encoder_internal_memory),
        estimate_basis_value(report.encoder_internal_memory),
        execution_path_name(report.execution_path),
        native_yuv_policy_name(report.native_yuv_policy),
        report.avoided_rgb_materialization_bytes,
        hdr_policy_name(report.hdr_policy),
        hdr_tone_mapping_value(report.hdr_tone_mapping),
        hdr_output_value(report.hdr_output),
        metadata_policy_name(report.metadata_policy),
        metadata_preserved_value(report.preserved_metadata),
        sharpen_value(report.sharpen),
        flatten_value(report.flatten),
        report.composite_layers,
        extend_value(report.extend),
        discarded_value(report.discarded),
    )
}

/// The `decoder_internal_bytes=` / `encoder_internal_bytes=` value: an integer
/// byte estimate, or `opaque` when no estimate is available.
fn estimate_bytes_value(estimate: CodecMemoryEstimate) -> String {
    match estimate {
        CodecMemoryEstimate::Estimated { bytes, .. } => bytes.to_string(),
        CodecMemoryEstimate::Opaque { .. } => "opaque".to_owned(),
    }
}

/// The `decoder_internal_basis=` / `encoder_internal_basis=` value: the
/// lowercase hyphenated basis or opaque note token.
fn estimate_basis_value(estimate: CodecMemoryEstimate) -> &'static str {
    match estimate {
        CodecMemoryEstimate::Estimated { basis, .. } => basis,
        CodecMemoryEstimate::Opaque { note } => note,
    }
}

/// The `sharpen=` value: `none` when disabled, or `sigma:amount:threshold`.
fn sharpen_value(sharpen: Option<SharpenOptions>) -> String {
    match sharpen {
        None => "none".to_owned(),
        Some(opts) => format!("{}:{}:{}", opts.sigma(), opts.amount(), opts.threshold()),
    }
}

/// The `flatten=` value: `none` when disabled or opaque no-op, or `#rrggbb`.
fn flatten_value(flatten: Option<FlattenOptions>) -> String {
    match flatten {
        None => "none".to_owned(),
        Some(opts) => opts.to_string(),
    }
}

/// The `extend=` value: `none` when disabled, or `top,right,bottom,left:bg`.
fn extend_value(extend: Option<ExtendOptions>) -> String {
    match extend {
        None => "none".to_owned(),
        Some(opts) => {
            let bg = match opts.background() {
                ExtendBackground::Edge => "edge".to_owned(),
                ExtendBackground::Solid { r, g, b, a } => {
                    let [r, g, b, a] = crate::extend::solid_pixel_u8(r, g, b, a);
                    format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
                }
            };
            format!(
                "{},{},{},{}:{bg}",
                opts.top(),
                opts.right(),
                opts.bottom(),
                opts.left()
            )
        }
    }
}

/// The `discarded=` value: class names joined by commas, or `none`.
fn discarded_value(discarded: crate::pipeline::DiscardedSet) -> String {
    if discarded.is_empty() {
        return "none".to_owned();
    }
    discarded
        .iter()
        .map(discarded_name)
        .collect::<Vec<_>>()
        .join(",")
}

/// The `precision=` value.
fn precision_name(precision: WorkingPrecision) -> &'static str {
    match precision {
        WorkingPrecision::F32 => "f32",
        WorkingPrecision::F64Reference => "f64-reference",
    }
}

/// The `kernel_level=` value: `"none"` when the 1:1 sRGB identity pass-through
/// bypassed the resample kernels, otherwise the same names as `--kernel-level=`.
/// Since 2026-11-16 `KernelLevel` is Ferrisma's own type without `Sve2`, which
/// no run ever reported (the kernels never select it), so `sve2` is no
/// longer a value.
fn kernel_level_value(level: KernelLevel, reason: KernelLevelReason) -> &'static str {
    if reason == KernelLevelReason::Bypassed {
        return "none";
    }
    kernel_level_name(level)
}

fn kernel_level_name(level: KernelLevel) -> &'static str {
    match level {
        KernelLevel::Scalar => "scalar",
        KernelLevel::Neon => "neon",
        KernelLevel::Avx2 => "avx2",
        KernelLevel::Avx512 => "avx512",
    }
}

/// The `color_signal=` value.
fn color_signal_name(signal: crate::pipeline::ColorSignal) -> &'static str {
    use crate::pipeline::ColorSignal;
    match signal {
        ColorSignal::Cicp => "cicp",
        ColorSignal::AssumedSrgb => "assumed-srgb",
        ColorSignal::RenderedIcc => "rendered-icc",
        ColorSignal::RenderedIccWithAgreeingCicp => "rendered-icc-with-agreeing-cicp",
    }
}

/// One class of the `discarded=` value.
fn discarded_name(class: crate::pipeline::Discarded) -> &'static str {
    use crate::pipeline::Discarded;
    match class {
        Discarded::GainMap => "gain-map",
        Discarded::Exif => "exif",
        Discarded::Xmp => "xmp",
        Discarded::OtherMetadata => "other-metadata",
        Discarded::IccProfile => "icc-profile",
        Discarded::UnknownContainerData => "unknown-container-data",
        Discarded::JpegReconstructionData => "jpeg-reconstruction-data",
        Discarded::Preview => "preview",
        Discarded::HiddenColor => "hidden-color",
        Discarded::Unpremultiplied => "unpremultiplied",
        Discarded::PrecisionReduced => "precision-reduced",
        Discarded::HdrDynamicRange => "hdr-dynamic-range",
        Discarded::HdrMetadata => "hdr-metadata",
    }
}

fn hdr_policy_name(policy: HdrPolicy) -> &'static str {
    match policy {
        HdrPolicy::Refuse => "refuse",
        HdrPolicy::Preserve => "preserve",
        HdrPolicy::ToneMapToSdr(_) => "tonemap",
    }
}

fn metadata_policy_name(policy: MetadataPolicy) -> &'static str {
    match policy {
        MetadataPolicy::DropAll => "drop",
        MetadataPolicy::RightsOnly => "rights",
        MetadataPolicy::KeepSafe => "safe",
    }
}

fn metadata_preserved_value(preserved: PreservedMetadata) -> &'static str {
    match (preserved.exif, preserved.xmp) {
        (false, false) => "none",
        (true, false) => "exif",
        (false, true) => "xmp",
        (true, true) => "exif,xmp",
    }
}

fn hdr_tone_mapping_value(mapping: Option<HdrToneMappingReport>) -> String {
    let Some(mapping) = mapping else {
        return "none".to_owned();
    };
    let transfer = match mapping.transfer {
        HdrTransfer::Pq => "pq",
        HdrTransfer::Hlg => "hlg",
    };
    let primaries = match mapping.primaries {
        HdrPrimaries::Srgb => "srgb",
        HdrPrimaries::DisplayP3 => "p3",
        HdrPrimaries::Bt2020 => "bt2020",
    };
    let operator = match mapping.operator {
        ToneMapOperator::Bt2408Eetf => "bt2408",
        ToneMapOperator::Reinhard => "reinhard",
        ToneMapOperator::Hable => "hable",
    };
    let mut out = format!(
        "{transfer}:{primaries}:{operator}:white={}:peak={}",
        mapping.reference_white_nits, mapping.source_peak_nits
    );
    if mapping.hlg_mode == Some(HlgReferenceMode::SceneReferred) {
        out.push_str(":scene");
    }
    out
}

fn hdr_output_value(hdr: Option<HdrOutputReport>) -> String {
    let Some(hdr) = hdr else {
        return "none".to_owned();
    };
    let transfer = match hdr.transfer {
        HdrTransfer::Pq => "pq",
        HdrTransfer::Hlg => "hlg",
    };
    let primaries = match hdr.primaries {
        HdrPrimaries::Srgb => "srgb",
        HdrPrimaries::DisplayP3 => "p3",
        HdrPrimaries::Bt2020 => "bt2020",
    };
    let mut out = format!("{transfer}:{primaries}");
    if let Some(clli) = hdr.clli {
        use std::fmt::Write as _;
        let _ = write!(out, ":clli={}/{}", clli.max_cll, clli.max_fall);
    }
    if let Some(target) = hdr.intensity_target_nits {
        use std::fmt::Write as _;
        let _ = write!(out, ":target={target}");
    }
    out
}

fn decode_scaling_name(scaling: DecodeScaling) -> &'static str {
    match scaling {
        DecodeScaling::FullResolution => "full-resolution",
        DecodeScaling::JpegHalf => "jpeg-half",
    }
}

fn execution_path_name(path: ExecutionPath) -> &'static str {
    match path {
        ExecutionPath::LinearRgb => "linear-rgb",
        ExecutionPath::NativeYuvCropPassthrough => "native-yuv-crop",
        ExecutionPath::NativeYuvPlanarResize => "native-yuv-resize",
    }
}

fn native_yuv_policy_name(policy: NativeYuvPolicy) -> &'static str {
    match policy {
        NativeYuvPolicy::Disabled => "disabled",
        NativeYuvPolicy::GammaDomainStrict => "gamma-domain-strict",
        NativeYuvPolicy::GammaDomainOrFallback => "gamma-domain-or-fallback",
    }
}

/// A `decoder_work:` count: the number, or `>=` and the lower bound.
fn work_count_value(count: crate::pipeline::WorkCount) -> String {
    use crate::pipeline::WorkCount;
    match count {
        WorkCount::Exact(count) => count.to_string(),
        WorkCount::AtLeast(count) => format!(">={count}"),
    }
}

#[cfg(test)]
mod tests {
    use super::{apply_option, is_version_request, read_input, version_text};
    use crate::pipeline::{OutputFormat, OutputGeometry, OutputSettings, TransformOptions};
    use std::io::{self, Cursor, Read};

    /// 8 by 8 pixels of `format` at its encoder's defaults, as the command
    /// starts before it applies the flags.
    fn options(format: OutputFormat) -> TransformOptions {
        TransformOptions::new(OutputGeometry::Exact {
            width: 8,
            height: 8,
        })
        .with_output(OutputSettings::default_for(format))
    }

    #[test]
    fn version_text_has_four_lines_in_order() {
        let text = version_text(Some("abc123"));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 4, "{text}");
        assert_eq!(lines[0], format!("ferrisma {}", env!("CARGO_PKG_VERSION")));
        assert_eq!(
            lines[1],
            format!(
                "target: {}-{}",
                std::env::consts::ARCH,
                std::env::consts::OS
            )
        );
        assert!(lines[2].starts_with("features: "), "{}", lines[2]);
        assert_eq!(lines[3], "build: abc123");
        assert_eq!(version_text(None).lines().last(), Some("build: unknown"));
        assert_eq!(
            version_text(Some("")).lines().last(),
            Some("build: unknown")
        );
    }

    #[test]
    fn version_flags_are_recognized_anywhere_after_the_program_name() {
        let owned = |list: &[&str]| {
            list.iter()
                .map(|s| (*s).to_owned())
                .collect::<Vec<String>>()
        };
        assert!(is_version_request(&owned(&["ferrisma", "--version"])));
        assert!(is_version_request(&owned(&["ferrisma", "-V"])));
        assert!(is_version_request(&owned(&[
            "ferrisma", "in.jpg", "out.webp", "8", "8", "-V"
        ])));
        assert!(!is_version_request(&owned(&["ferrisma", "--versions"])));
        assert!(!is_version_request(&owned(&["--version"])));
        assert!(!is_version_request(&owned(&["ferrisma", "-v"])));
    }

    #[test]
    fn accepts_input_at_the_limit_and_rejects_one_byte_more() {
        assert_eq!(read_input(Cursor::new(b"abc"), 3).unwrap(), b"abc");
        let error = read_input(Cursor::new(b"abcd"), 3).unwrap_err();
        assert!(matches!(
            error,
            super::ReadInputError::LimitExceeded { limit: 3 }
        ));
        assert_eq!(read_input(Cursor::new(b""), 0).unwrap(), [] as [u8; 0]);
        assert!(matches!(
            read_input(Cursor::new(b"a"), 0),
            Err(super::ReadInputError::LimitExceeded { limit: 0 })
        ));
    }

    #[test]
    fn bounds_streams_without_metadata_to_the_limit_plus_one_byte() {
        let mut reader = io::repeat(42).take(1_000_000);
        assert!(matches!(
            read_input(&mut reader, 3),
            Err(super::ReadInputError::LimitExceeded { limit: 3 })
        ));
        assert_eq!(reader.limit(), 999_996);
    }

    #[test]
    fn propagates_read_errors() {
        struct Broken;
        impl Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("failed input"))
            }
        }
        match read_input(Broken, 3).unwrap_err() {
            super::ReadInputError::Io(error) => assert_eq!(error.kind(), io::ErrorKind::Other),
            other @ super::ReadInputError::LimitExceeded { .. } => {
                panic!("expected io error, got {other:?}")
            }
        }
    }

    /// `--avif-decoder=` chooses the AV1 decoder of AVIF input (since
    /// 2026-11-22): dav1d by default, libaom as the reference; any other
    /// value is an unknown option, not a fallback.
    #[test]
    fn avif_decoder_defaults_to_dav1d_and_libaom_is_explicit() {
        use crate::pipeline::AvifDecoder;
        assert_eq!(
            options(OutputFormat::Avif).avif_decoder(),
            AvifDecoder::Dav1d
        );
        for (flag, decoder) in [
            ("--avif-decoder=dav1d", AvifDecoder::Dav1d),
            ("--avif-decoder=libaom", AvifDecoder::Libaom),
        ] {
            for format in [OutputFormat::Avif, OutputFormat::WebP, OutputFormat::JpegXl] {
                let options = apply_option(options(format), flag).unwrap();
                assert_eq!(options.avif_decoder(), decoder, "{flag}");
            }
        }
        for flag in [
            "--avif-decoder=aom",
            "--avif-decoder=auto",
            "--avif-decoder=",
        ] {
            let error = apply_option(options(OutputFormat::Avif), flag).unwrap_err();
            assert!(error.to_string().starts_with("unknown option"), "{error}");
        }
    }

    #[test]
    fn kernel_level_defaults_to_none_and_avx512_is_explicit() {
        use crate::pipeline::KernelLevel;
        assert_eq!(options(OutputFormat::Avif).kernel_level_ceiling(), None);
        for (flag, level) in [
            ("--kernel-level=scalar", KernelLevel::Scalar),
            ("--kernel-level=neon", KernelLevel::Neon),
            ("--kernel-level=avx2", KernelLevel::Avx2),
            ("--kernel-level=avx512", KernelLevel::Avx512),
        ] {
            let options = apply_option(options(OutputFormat::Avif), flag).unwrap();
            assert_eq!(options.kernel_level_ceiling(), Some(level), "{flag}");
        }
    }

    /// `--jxl-depth=` sets the depth of either profile, in any order with
    /// the profile flags (since 2026-11-15); it needs `.jxl` output.
    #[test]
    fn jxl_depth_is_kept_across_the_profile_flags() {
        use crate::pipeline::{BitDepth, JpegXlLossless, JpegXlOptions};
        let jxl = || options(OutputFormat::JpegXl);
        let options = apply_option(jxl(), "--jxl-depth=12").unwrap();
        let options = apply_option(options, "--jxl-lossless").unwrap();
        assert_eq!(
            options.output(),
            &OutputSettings::JpegXl(JpegXlOptions::Lossless(
                JpegXlLossless::default().with_depth(BitDepth::Exact(12))
            ))
        );
        let options = apply_option(jxl(), "--jxl-distance=0.5").unwrap();
        let options = apply_option(options, "--jxl-depth=16").unwrap();
        let OutputSettings::JpegXl(jpeg_xl) = options.output() else {
            panic!("JPEG XL output");
        };
        assert_eq!(jpeg_xl.depth(), BitDepth::Exact(16));
        assert!(apply_option(options, "--jxl-depth=x").is_err());
        assert!(apply_option(self::options(OutputFormat::Avif), "--jxl-depth=10").is_err());
    }

    #[test]
    fn selects_jpeg_xl_output_settings_and_rejects_foreign_ones() {
        use crate::pipeline::{JpegXlLossless, JpegXlLossy, JpegXlOptions};
        let jxl = || options(OutputFormat::JpegXl);
        assert_eq!(
            jxl().output(),
            &OutputSettings::JpegXl(JpegXlOptions::Lossy(JpegXlLossy::default()))
        );
        let options = apply_option(jxl(), "--jxl-distance=0.5").unwrap();
        assert_eq!(
            options.output(),
            &OutputSettings::JpegXl(JpegXlOptions::Lossy(
                JpegXlLossy::default().with_distance(0.5)
            ))
        );
        assert!(apply_option(options, "--jxl-distance=abc").is_err());
        let options = apply_option(jxl(), "--jxl-lossless").unwrap();
        assert_eq!(
            options.output(),
            &OutputSettings::JpegXl(JpegXlOptions::Lossless(JpegXlLossless::default()))
        );
        // Another output's flags name the output they need.
        for (flag, needs) in [
            ("--avif-quality=80", "--avif-quality requires .avif output"),
            ("--avif-speed=4", "--avif-speed requires .avif output"),
            ("--avif-chroma=420", "--avif-chroma requires .avif output"),
            ("--webp-quality=80", "--webp-quality requires .webp output"),
            ("--webp-method=4", "--webp-method requires .webp output"),
        ] {
            let error = apply_option(jxl(), flag).unwrap_err();
            assert_eq!(error.to_string(), needs, "{flag}");
        }
        // JPEG XL flags require .jxl output.
        for flag in ["--jxl-lossless", "--jxl-distance=1"] {
            let error = apply_option(self::options(OutputFormat::Avif), flag).unwrap_err();
            assert!(error.to_string().contains(".jxl"), "{flag}: {error}");
        }
    }

    #[test]
    fn rejects_conflicting_jpeg_xl_modes() {
        let args: Vec<String> = [
            "ferrisma",
            "missing.jpg",
            "out.jxl",
            "8",
            "8",
            "--jxl-lossless",
            "--jxl-distance=1.5",
        ]
        .map(String::from)
        .to_vec();
        let error = super::run(&args, None).unwrap_err();
        assert_eq!(
            error.to_string(),
            "--jxl-lossless and --jxl-distance are mutually exclusive"
        );
    }

    #[test]
    fn filter_and_fit_flags_replace_area_and_refuse_conflicts() {
        use crate::pipeline::{ResizeFilter, ResizeFit, ResizeOptions};

        let area = apply_option(options(OutputFormat::WebP), "--filter=area").unwrap();
        assert_eq!(area.filter(), ResizeFilter::Area);
        let lanczos = apply_option(options(OutputFormat::WebP), "--filter=lanczos3").unwrap();
        assert_eq!(lanczos.filter(), ResizeFilter::Lanczos3);

        for (flag, expected_fit) in [
            ("--fit=inside", ResizeFit::Inside),
            ("--fit=cover", ResizeFit::Cover),
            ("--fit=fill", ResizeFit::Fill),
        ] {
            let fitted = apply_option(options(OutputFormat::WebP), flag).unwrap();
            assert_eq!(
                fitted.geometry(),
                &OutputGeometry::Resize(
                    ResizeOptions::default()
                        .with_width(8)
                        .with_height(8)
                        .with_fit(expected_fit)
                ),
                "{flag}"
            );
        }

        let args: Vec<String> = ["ferrisma", "missing.jpg", "out.webp", "8", "8", "--area"]
            .map(String::from)
            .to_vec();
        let error = super::run(&args, None).unwrap_err();
        assert_eq!(error.to_string(), "unknown option: --area");
    }

    /// Owner decision of 2026-11-15: every flag may be given once, and a
    /// pair of contradictory flags is refused with both names, before any
    /// input is read (the input file does not exist).
    #[test]
    fn refuses_repeated_and_contradictory_flags_before_reading_input() {
        let run = |output: &str, flags: &[&str]| {
            let mut args: Vec<String> = ["ferrisma", "missing.jpg", output, "8", "8"]
                .map(String::from)
                .to_vec();
            args.extend(flags.iter().map(|flag| (*flag).to_owned()));
            super::run(&args, None).unwrap_err().to_string()
        };
        for (output, flags, message) in [
            (
                "out.webp",
                &["--transform-threads=4", "--transform-threads=1"][..],
                "--transform-threads may only be given once",
            ),
            (
                "out.webp",
                &["--transform-threads=1", "--transform-threads=1"],
                "--transform-threads may only be given once",
            ),
            (
                "out.avif",
                &["--avif-quality=50", "--avif-quality=60"],
                "--avif-quality may only be given once",
            ),
            (
                "out.avif",
                &["--avif-depth=8", "--avif-depth=10"],
                "--avif-depth may only be given once",
            ),
            (
                "out.avif",
                &["--kernel-level=scalar", "--kernel-level=neon"],
                "--kernel-level may only be given once",
            ),
            (
                "out.avif",
                &["--filter=area", "--filter=lanczos3"],
                "--filter may only be given once",
            ),
            (
                "out.webp",
                &["--webp-lossless", "--webp-lossless"],
                "--webp-lossless may only be given once",
            ),
            (
                "out.webp",
                &["--crop=0,0,4,4", "--crop=1,1,4,4"],
                "--crop may only be given once",
            ),
            (
                "out.webp",
                &["--use-rendered-icc", "--assume-srgb"],
                "--assume-srgb and --use-rendered-icc are mutually exclusive",
            ),
            (
                "out.webp",
                &["--webp-level=6", "--webp-quality=80"],
                "--webp-level and --webp-quality are mutually exclusive",
            ),
            (
                "out.webp",
                &["--webp-method=4", "--webp-lossless"],
                "--webp-lossless and --webp-method are mutually exclusive",
            ),
            (
                "out.jxl",
                &["--jxl-distance=1.5", "--jxl-lossless"],
                "--jxl-lossless and --jxl-distance are mutually exclusive",
            ),
        ] {
            assert_eq!(run(output, flags), message, "{flags:?}");
        }
        // An unknown flag stays unknown, even when repeated.
        assert!(
            run("out.webp", &["--fast", "--fast"]).starts_with("unknown option: --fast"),
            "repeated unknown flag"
        );
    }

    /// The `report:` line names both backends (issue #217), the color
    /// signal (issue #212) and what was discarded (ADR-0042 D2; nothing for
    /// this untagged JFIF file); keys are appended, so the existing ones
    /// keep their order.
    #[cfg(all(feature = "jpeg-read", feature = "webp-write"))]
    #[test]
    fn report_line_names_the_decoder_and_encoder_backends() {
        use crate::pipeline::{ImageFormat, InputProfilePolicy, transcode};
        let output = transcode(
            include_bytes!("../tests/fixtures/sample.jpg"),
            ImageFormat::Jpeg,
            &options(OutputFormat::WebP)
                .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing),
        )
        .unwrap();
        let line = super::report_line(&output);
        assert!(line.starts_with("report: open_us="), "{line}");
        assert!(line.contains(" precision=f32 "), "{line}");
        let dec_bytes = output
            .report
            .decoder_internal_memory
            .estimated_bytes()
            .expect("JPEG decoder reports an estimate");
        let enc_bytes = output
            .report
            .encoder_internal_memory
            .estimated_bytes()
            .expect("WebP encoder reports an estimate");
        assert!(
            line.ends_with(&format!(
                " encoder=libwebp decoder=libjpeg-turbo color_signal=assumed-srgb \
                 input_depth=8 depth=8 \
                 decoder_internal_bytes={dec_bytes} decoder_internal_basis=jpeg-baseline-imcu-strip \
                 encoder_internal_bytes={enc_bytes} encoder_internal_basis=webp-lossy-vp8-encode \
                 execution_path=linear-rgb native_yuv_policy=disabled avoided_rgb_bytes=0 \
                 hdr_policy=refuse hdr_tone_mapping=none hdr_output=none \
                 metadata_policy=drop metadata_preserved=none sharpen=none flatten=none composites=0 extend=none \
                 discarded=none"
            )),
            "{line}"
        );
    }

    /// Exit status 2 for a wrong command line, including the engine's
    /// `InvalidOptions`, and 1 for every other error, `Internal` from a
    /// caught panic included (since 2026-11-16).
    #[cfg(feature = "jpeg-read")]
    #[test]
    fn exit_status_separates_usage_from_processing_errors() {
        use super::{exit_status, failure_line, usage};
        use crate::pipeline::{
            EncodeError, EncodeRequest, EncoderBackend, ImageFormat, RowEncoder, transcode,
            transcode_with,
        };
        struct Panics;
        impl EncoderBackend for Panics {
            fn format(&self) -> OutputFormat {
                OutputFormat::WebP
            }
            fn name(&self) -> &'static str {
                "test-panic"
            }
            fn begin(&self, _: &EncodeRequest) -> Result<Box<dyn RowEncoder + '_>, EncodeError> {
                panic!("test backend panics in begin")
            }
        }
        let jpeg = include_bytes!("../tests/fixtures/sample.jpg");
        let webp = options(OutputFormat::WebP);
        assert_eq!(exit_status(&*usage("unknown option: --fast")), 2);
        let invalid = transcode(
            jpeg,
            ImageFormat::Jpeg,
            &webp.clone().with_geometry(OutputGeometry::Exact {
                width: 0,
                height: 8,
            }),
        )
        .unwrap_err();
        assert_eq!(exit_status(&invalid), 2);
        assert_eq!(
            failure_line(&invalid),
            "failure: kind=invalid-options reason=none"
        );
        let refused = transcode(jpeg, ImageFormat::Jpeg, &webp).unwrap_err();
        assert_eq!(exit_status(&refused), 1);
        assert_eq!(
            failure_line(&refused),
            "failure: kind=unsupported-color reason=color-signal-missing"
        );
        let internal = transcode_with(
            jpeg,
            ImageFormat::Jpeg,
            &webp
                .clone()
                .with_profile_policy(crate::pipeline::InputProfilePolicy::AssumeSrgbIfMissing),
            &Panics,
        )
        .unwrap_err();
        assert_eq!(exit_status(&internal), 1);
        assert_eq!(
            failure_line(&internal),
            "failure: kind=internal reason=none"
        );
        let io: Box<dyn std::error::Error> = "cannot read missing.jpg".into();
        assert_eq!(exit_status(&*io), 1);
        let processing_io = crate::pipeline::ProcessingError::io(
            "cannot read missing.jpg: not found",
            io::Error::new(io::ErrorKind::NotFound, "not found"),
        );
        assert_eq!(exit_status(&processing_io), 1);
        assert_eq!(failure_line(&processing_io), "failure: kind=io reason=none");
        assert_eq!(
            std::error::Error::source(&processing_io)
                .and_then(|source| source.downcast_ref::<io::Error>())
                .map(io::Error::kind),
            Some(io::ErrorKind::NotFound)
        );
        // The output limit is a processing error with its own kind (since
        // 2026-11-16; `resource-exhausted` before).
        #[cfg(feature = "webp-write")]
        {
            let too_large = transcode(
                jpeg,
                ImageFormat::Jpeg,
                &webp
                    .clone()
                    .with_profile_policy(crate::pipeline::InputProfilePolicy::AssumeSrgbIfMissing)
                    .with_max_output_bytes(16),
            )
            .unwrap_err();
            assert_eq!(exit_status(&too_large), 1);
            assert_eq!(
                failure_line(&too_large),
                "failure: kind=output-limit-exceeded reason=none"
            );
        }
    }

    /// The enum values of the `report:` and `decoder_work:` lines are the
    /// CLI's own names (since 2026-11-16): lower-case and hyphenated, not
    /// `Debug` and not the kernels crate's `Display`.
    #[test]
    fn report_value_names_are_owned_by_the_cli() {
        use super::{
            color_signal_name, discarded_name, kernel_level_name, kernel_level_value,
            precision_name, work_count_value,
        };
        use crate::pipeline::{
            ColorSignal, Discarded, KernelLevel, KernelLevelReason, WorkCount, WorkingPrecision,
        };
        assert_eq!(precision_name(WorkingPrecision::F32), "f32");
        assert_eq!(
            precision_name(WorkingPrecision::F64Reference),
            "f64-reference"
        );
        for (level, name) in [
            (KernelLevel::Scalar, "scalar"),
            (KernelLevel::Neon, "neon"),
            (KernelLevel::Avx2, "avx2"),
            (KernelLevel::Avx512, "avx512"),
        ] {
            assert_eq!(kernel_level_name(level), name);
            assert_eq!(kernel_level_value(level, KernelLevelReason::Detected), name);
        }
        assert_eq!(
            kernel_level_value(KernelLevel::Scalar, KernelLevelReason::Bypassed),
            "none"
        );
        for (signal, name) in [
            (ColorSignal::Cicp, "cicp"),
            (ColorSignal::AssumedSrgb, "assumed-srgb"),
            (ColorSignal::RenderedIcc, "rendered-icc"),
            (
                ColorSignal::RenderedIccWithAgreeingCicp,
                "rendered-icc-with-agreeing-cicp",
            ),
        ] {
            assert_eq!(color_signal_name(signal), name);
        }
        for (class, name) in [
            (Discarded::GainMap, "gain-map"),
            (Discarded::Exif, "exif"),
            (Discarded::Xmp, "xmp"),
            (Discarded::OtherMetadata, "other-metadata"),
            (Discarded::IccProfile, "icc-profile"),
            (Discarded::UnknownContainerData, "unknown-container-data"),
            (
                Discarded::JpegReconstructionData,
                "jpeg-reconstruction-data",
            ),
            (Discarded::Preview, "preview"),
            (Discarded::HiddenColor, "hidden-color"),
            (Discarded::Unpremultiplied, "unpremultiplied"),
            (Discarded::PrecisionReduced, "precision-reduced"),
            (Discarded::HdrDynamicRange, "hdr-dynamic-range"),
            (Discarded::HdrMetadata, "hdr-metadata"),
        ] {
            assert_eq!(discarded_name(class), name);
        }
        assert_eq!(work_count_value(WorkCount::Exact(7)), "7");
        assert_eq!(work_count_value(WorkCount::AtLeast(7)), ">=7");
        let estimated = crate::pipeline::CodecMemoryEstimate::Estimated {
            bytes: 4096,
            basis: "jpeg-baseline-imcu-strip",
        };
        assert_eq!(super::estimate_bytes_value(estimated), "4096");
        assert_eq!(
            super::estimate_basis_value(estimated),
            "jpeg-baseline-imcu-strip"
        );
        let opaque = crate::pipeline::CodecMemoryEstimate::Opaque {
            note: "external-encoder-backend",
        };
        assert_eq!(super::estimate_bytes_value(opaque), "opaque");
        assert_eq!(
            super::estimate_basis_value(opaque),
            "external-encoder-backend"
        );
    }

    /// Owner decision of 2026-11-15 (ADR-0043 D4): each output has its
    /// encoder's own flags on its own scale; the former
    /// format-independent `--quality=`, `--speed=` and `--chroma=` are
    /// unknown options that name the replacements.
    #[test]
    fn encoder_flags_are_per_format() {
        use crate::pipeline::{
            AvifOptions, BitDepth, ChromaSubsampling, WebpLossless, WebpLossy, WebpOptions,
        };
        let mut avif = options(OutputFormat::Avif);
        for flag in [
            "--avif-quality=70",
            "--avif-alpha-quality=90",
            "--avif-speed=8",
            "--avif-depth=10",
            "--avif-chroma=420",
        ] {
            avif = apply_option(avif, flag).unwrap();
        }
        assert_eq!(
            avif.output(),
            &OutputSettings::Avif(
                AvifOptions::default()
                    .with_quality(70)
                    .with_alpha_quality(90)
                    .with_speed(8)
                    .with_depth(BitDepth::Exact(10))
                    .with_chroma(ChromaSubsampling::Yuv420)
            )
        );
        let webp = apply_option(options(OutputFormat::WebP), "--webp-quality=80").unwrap();
        let webp = apply_option(webp, "--webp-method=6").unwrap();
        assert_eq!(
            webp.output(),
            &OutputSettings::WebP(WebpOptions::Lossy(
                WebpLossy::default().with_quality(80.0).with_method(6)
            ))
        );
        let lossless = apply_option(options(OutputFormat::WebP), "--webp-level=9").unwrap();
        assert_eq!(
            lossless.output(),
            &OutputSettings::WebP(WebpOptions::Lossless(WebpLossless::new(9)))
        );
        for flag in ["--webp-quality=80", "--webp-level=4", "--webp-lossless"] {
            let error = apply_option(options(OutputFormat::Avif), flag).unwrap_err();
            assert!(
                error.to_string().ends_with("requires .webp output"),
                "{error}"
            );
        }
        for flag in [
            "--avif-quality=80",
            "--avif-alpha-quality=90",
            "--avif-speed=4",
            "--avif-depth=10",
            "--avif-chroma=420",
        ] {
            let error = apply_option(options(OutputFormat::WebP), flag).unwrap_err();
            assert!(
                error.to_string().ends_with("requires .avif output"),
                "{flag}: {error}"
            );
        }
        for flag in ["--quality=80", "--speed=6", "--chroma=420"] {
            let error = apply_option(options(OutputFormat::Avif), flag).unwrap_err();
            let message = error.to_string();
            assert!(
                message.starts_with(&format!("unknown option: {flag} (removed on 2026-11-15")),
                "{message}"
            );
            assert!(message.contains("--avif-quality="), "{message}");
        }
    }

    #[test]
    fn the_removed_backend_selections_are_unknown_options() {
        // One JPEG XL reader since 2026-11-15 (ADR-0032): the former
        // `--jxl-decoder=` selector is refused, not ignored.
        // So is the former `--avif-encoder=` (one AVIF writer since then).
        for flag in [
            "--jxl-decoder=libjxl-rs",
            "--jxl-decoder=jxl-oxide",
            "--avif-encoder=libavif",
            "--avif-encoder=rav1e",
        ] {
            let error = apply_option(options(OutputFormat::Avif), flag).unwrap_err();
            assert!(error.to_string().starts_with("unknown option"), "{error}");
        }
    }

    #[test]
    fn output_extensions_are_case_insensitive() {
        use super::{exit_status, parse_output_format};
        use std::path::Path;

        struct TempDir(std::path::PathBuf);
        impl Drop for TempDir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }

        for (name, expected) in [
            ("out.avif", OutputFormat::Avif),
            ("OUT.AVIF", OutputFormat::Avif),
            ("out.Avif", OutputFormat::Avif),
            ("out.webp", OutputFormat::WebP),
            ("OUT.WEBP", OutputFormat::WebP),
            ("out.WebP", OutputFormat::WebP),
            ("out.png", OutputFormat::Png),
            ("OUT.PNG", OutputFormat::Png),
            ("out.PnG", OutputFormat::Png),
            ("out.jpg", OutputFormat::Jpeg),
            ("OUT.JPG", OutputFormat::Jpeg),
            ("out.JpEg", OutputFormat::Jpeg),
            ("out.jxl", OutputFormat::JpegXl),
            ("OUT.JXL", OutputFormat::JpegXl),
            ("out.JxL", OutputFormat::JpegXl),
        ] {
            assert_eq!(
                parse_output_format(Path::new(name)).unwrap(),
                expected,
                "{name}"
            );
        }

        for invalid in ["out", "out.bmp", "OUT.GIF"] {
            let error = parse_output_format(Path::new(invalid)).unwrap_err();
            assert_eq!(exit_status(&*error), 2, "{invalid}: {error}");
            assert_eq!(
                error.to_string(),
                "output must have a .avif, .webp, .png, .jpg, .jpeg or .jxl extension",
                "{invalid}"
            );
        }

        // End-to-end through `run`: uppercase and mixed-case output paths
        // select their format and accept format-specific flags rather than
        // failing with a usage error on the extension. Use a fresh temporary
        // directory so the test never depends on working-tree files.
        let temp_dir = {
            let pid = std::process::id();
            let mut attempt = 0_u32;
            loop {
                let candidate =
                    std::env::temp_dir().join(format!("ferrisma-cli-ext-{pid}-{attempt}"));
                match std::fs::create_dir(&candidate) {
                    Ok(()) => break TempDir(candidate),
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                        attempt += 1;
                    }
                    Err(error) => panic!("create temp dir {}: {error}", candidate.display()),
                }
            }
        };
        let missing_input = temp_dir.0.join("MISSING.JPG");
        let missing_input_arg = missing_input.to_str().unwrap().to_owned();
        let expected_prefix = format!("cannot read {}:", missing_input.display());

        for (output, flag) in [
            ("OUT.AVIF", "--avif-quality=70"),
            ("out.Avif", "--avif-speed=6"),
            ("OUT.WEBP", "--webp-quality=80"),
            ("out.WebP", "--webp-lossless"),
            ("OUT.PNG", "--png-compression=fast"),
            ("out.PnG", "--png-filter=paeth"),
            ("OUT.JPG", "--jpeg-quality=82"),
            ("out.JpEg", "--jpeg-progressive"),
            ("OUT.JXL", "--jxl-lossless"),
            ("out.JxL", "--jxl-distance=1.0"),
        ] {
            let output_arg = temp_dir.0.join(output).to_str().unwrap().to_owned();
            let args = vec![
                "ferrisma".to_owned(),
                missing_input_arg.clone(),
                output_arg,
                "8".to_owned(),
                "8".to_owned(),
                flag.to_owned(),
            ];
            let error = super::run(&args, None).unwrap_err();
            assert_eq!(exit_status(&*error), 1, "{output} {flag}: {error}");
            assert!(
                error.to_string().starts_with(&expected_prefix),
                "{output} {flag}: {error}"
            );
        }
    }

    #[test]
    fn jpeg_flags_parse_and_reject_foreign_and_invalid_values() {
        use crate::pipeline::{ChromaSubsampling, JpegOptions, JpegScanMode};

        let mut jpeg = options(OutputFormat::Jpeg);
        for flag in [
            "--jpeg-quality=82",
            "--jpeg-chroma=444",
            "--jpeg-progressive",
        ] {
            jpeg = apply_option(jpeg, flag).unwrap();
        }
        assert_eq!(
            jpeg.output(),
            &OutputSettings::Jpeg(
                JpegOptions::default()
                    .with_quality(82)
                    .with_chroma(ChromaSubsampling::Yuv444)
                    .with_scan_mode(JpegScanMode::Progressive)
            )
        );

        for (flag, expected) in [
            ("--jpeg-chroma=420", ChromaSubsampling::Yuv420),
            ("--jpeg-chroma=422", ChromaSubsampling::Yuv422),
            ("--jpeg-chroma=444", ChromaSubsampling::Yuv444),
        ] {
            let parsed = apply_option(options(OutputFormat::Jpeg), flag).unwrap();
            assert_eq!(
                parsed.output(),
                &OutputSettings::Jpeg(JpegOptions::default().with_chroma(expected))
            );
        }

        let baseline = apply_option(options(OutputFormat::Jpeg), "--jpeg-baseline").unwrap();
        assert_eq!(
            baseline.output(),
            &OutputSettings::Jpeg(JpegOptions::default().with_scan_mode(JpegScanMode::Baseline))
        );

        for bad in ["--jpeg-quality=abc", "--jpeg-chroma=411"] {
            assert!(
                apply_option(options(OutputFormat::Jpeg), bad).is_err(),
                "{bad} must be rejected"
            );
        }

        for flag in [
            "--jpeg-quality=80",
            "--jpeg-chroma=420",
            "--jpeg-progressive",
            "--jpeg-baseline",
        ] {
            let err = apply_option(options(OutputFormat::WebP), flag).unwrap_err();
            assert!(
                err.to_string().contains(".jpg/.jpeg"),
                "foreign flag {flag} should name .jpg/.jpeg: {err}"
            );
        }

        let exclusive = [
            "--jpeg-progressive".to_owned(),
            "--jpeg-baseline".to_owned(),
        ];
        assert!(super::refuse_exclusive_flags(&exclusive).is_err());
    }

    #[test]
    fn png_flags_parse_and_reject_foreign_and_invalid_values() {
        use crate::pipeline::{BitDepth, PngCompression, PngFilter, PngOptions};

        let mut png = options(OutputFormat::Png);
        for flag in [
            "--png-compression=best",
            "--png-filter=up",
            "--png-depth=16",
        ] {
            png = apply_option(png, flag).unwrap();
        }
        assert_eq!(
            png.output(),
            &OutputSettings::Png(
                PngOptions::default()
                    .with_compression(PngCompression::Best)
                    .with_filter(PngFilter::Up)
                    .with_depth(BitDepth::Exact(16))
            )
        );

        for (flag, expected) in [
            ("--png-compression=fastest", PngCompression::Fastest),
            ("--png-compression=fast", PngCompression::Fast),
            ("--png-compression=balanced", PngCompression::Balanced),
            ("--png-compression=best", PngCompression::Best),
            ("--png-compression=0", PngCompression::Level(0)),
            ("--png-compression=9", PngCompression::Level(9)),
        ] {
            let parsed = apply_option(options(OutputFormat::Png), flag).unwrap();
            assert_eq!(
                parsed.output(),
                &OutputSettings::Png(PngOptions::default().with_compression(expected)),
                "{flag}"
            );
        }

        for (flag, expected) in [
            ("--png-filter=adaptive", PngFilter::Adaptive),
            ("--png-filter=none", PngFilter::None),
            ("--png-filter=sub", PngFilter::Sub),
            ("--png-filter=up", PngFilter::Up),
            ("--png-filter=average", PngFilter::Average),
            ("--png-filter=paeth", PngFilter::Paeth),
        ] {
            let parsed = apply_option(options(OutputFormat::Png), flag).unwrap();
            assert_eq!(
                parsed.output(),
                &OutputSettings::Png(PngOptions::default().with_filter(expected)),
                "{flag}"
            );
        }

        // Invalid PNG option values fail parsing (out-of-range `--png-depth=10`
        // is refused by the engine before decoding, matching `--avif-depth=` / `--jxl-depth=`).
        for bad in [
            "--png-compression=10",
            "--png-compression=ultra",
            "--png-filter=minsum",
            "--png-depth=abc",
        ] {
            assert!(
                apply_option(options(OutputFormat::Png), bad).is_err(),
                "{bad}"
            );
        }

        // PNG flags on non-PNG output are refused with `.png`.
        for flag in [
            "--png-compression=fast",
            "--png-filter=paeth",
            "--png-depth=8",
        ] {
            for format in [OutputFormat::Avif, OutputFormat::WebP, OutputFormat::JpegXl] {
                let err = apply_option(options(format), flag).unwrap_err();
                assert!(
                    err.to_string().ends_with("requires .png output"),
                    "{flag} on {format:?}: {err}"
                );
            }
        }

        // Non-PNG encoder flags on `.png` output are refused before decoding.
        for flag in ["--avif-quality=60", "--webp-quality=80", "--jxl-lossless"] {
            let err = apply_option(options(OutputFormat::Png), flag).unwrap_err();
            assert!(err.to_string().contains("requires ."), "{flag}: {err}");
        }

        // Repeated PNG flags fail before reading input.
        for flags in [
            &["--png-compression=fast", "--png-compression=best"][..],
            &["--png-filter=none", "--png-filter=paeth"][..],
            &["--png-depth=8", "--png-depth=16"][..],
        ] {
            let mut args: Vec<String> = ["ferrisma", "missing.png", "out.png", "8", "8"]
                .map(String::from)
                .to_vec();
            args.extend(flags.iter().map(|flag| (*flag).to_owned()));
            let err = super::run(&args, None).unwrap_err();
            assert_eq!(super::exit_status(&*err), 2, "{flags:?}: {err}");
            assert!(
                err.to_string().contains("may only be given once"),
                "{flags:?}: {err}"
            );
        }
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn hdr_flags_parse_in_any_order_and_reject_invalid_combinations() {
        use crate::pipeline::{HdrPolicy, HdrToneMapOptions, ToneMapOperator};

        // Default is HdrPolicy::Refuse.
        assert_eq!(options(OutputFormat::WebP).hdr_policy(), HdrPolicy::Refuse);

        let refuse = apply_option(options(OutputFormat::WebP), "--hdr=refuse").unwrap();
        assert_eq!(refuse.hdr_policy(), HdrPolicy::Refuse);

        // --hdr=tonemap enables default BT.2408 options.
        let tonemap = apply_option(options(OutputFormat::WebP), "--hdr=tonemap").unwrap();
        assert_eq!(
            tonemap.hdr_policy(),
            HdrPolicy::ToneMapToSdr(HdrToneMapOptions::default())
        );

        // Sub-flags work in any order with --hdr=tonemap (before or after).
        let base = options(OutputFormat::WebP);
        let base = apply_option(base, "--hdr-reference-white=100").unwrap();
        let base = apply_option(base, "--hdr-peak-nits=4000").unwrap();
        let base = apply_option(base, "--hdr-operator=reinhard").unwrap();
        let base = apply_option(base, "--hdr=tonemap").unwrap();
        assert_eq!(
            base.hdr_policy(),
            HdrPolicy::ToneMapToSdr(
                HdrToneMapOptions::default()
                    .with_reference_white_nits(100.0)
                    .with_source_peak_nits(Some(4000.0))
                    .with_operator(ToneMapOperator::Reinhard)
            )
        );

        let hable = apply_option(
            apply_option(options(OutputFormat::WebP), "--hdr=tonemap").unwrap(),
            "--hdr-operator=hable",
        )
        .unwrap();
        assert_eq!(
            hable.hdr_policy(),
            HdrPolicy::ToneMapToSdr(
                HdrToneMapOptions::default().with_operator(ToneMapOperator::Hable)
            )
        );

        // Unknown / malformed HDR flag values fail with usage error (exit 2 via run).
        for bad in [
            "--hdr=clip",
            "--hdr-operator=aces",
            "--hdr-reference-white=abc",
            "--hdr-peak-nits=xyz",
        ] {
            assert!(
                apply_option(options(OutputFormat::WebP), bad).is_err(),
                "{bad}"
            );
            let args: Vec<String> = ["ferrisma", "missing.avif", "out.webp", "8", "8", bad]
                .map(String::from)
                .to_vec();
            let error = super::run(&args, None).unwrap_err();
            assert_eq!(super::exit_status(&*error), 2, "{bad}: {error}");
        }

        // Sub-flags without --hdr=tonemap are rejected before reading input.
        for flags in [
            &["--hdr-reference-white=203"][..],
            &["--hdr-peak-nits=1000"][..],
            &["--hdr-operator=bt2408"][..],
            &["--hdr-hlg-mode=scene"][..],
            &["--hdr=refuse", "--hdr-reference-white=203"][..],
            &["--hdr=preserve", "--hdr-hlg-mode=scene"][..],
        ] {
            let mut args: Vec<String> = ["ferrisma", "missing.avif", "out.webp", "8", "8"]
                .map(String::from)
                .to_vec();
            args.extend(flags.iter().map(|flag| (*flag).to_owned()));
            let error = super::run(&args, None).unwrap_err();
            assert_eq!(super::exit_status(&*error), 2, "{flags:?}: {error}");
            assert!(
                error.to_string().contains("--hdr=tonemap"),
                "{flags:?}: {error}"
            );
        }

        // `--hdr=preserve` and `--hdr-hlg-mode=display|scene` parse cleanly.
        let preserve = apply_option(options(OutputFormat::Avif), "--hdr=preserve").unwrap();
        assert_eq!(preserve.hdr_policy(), crate::pipeline::HdrPolicy::Preserve);
        let scene = apply_option(options(OutputFormat::WebP), "--hdr=tonemap").unwrap();
        let scene = apply_option(scene, "--hdr-hlg-mode=scene").unwrap();
        assert_eq!(
            scene.hdr_policy(),
            crate::pipeline::HdrPolicy::ToneMapToSdr(
                crate::pipeline::HdrToneMapOptions::default()
                    .with_hlg_mode(crate::pipeline::HlgReferenceMode::SceneReferred)
            )
        );
        assert_eq!(super::hdr_output_value(None), "none");
        assert_eq!(
            super::hdr_output_value(Some(crate::pipeline::HdrOutputReport {
                transfer: crate::pipeline::HdrTransfer::Pq,
                primaries: crate::pipeline::HdrPrimaries::Bt2020,
                clli: Some(crate::pipeline::HdrContentLightLevel {
                    max_cll: 1000,
                    max_fall: 400,
                }),
                intensity_target_nits: None,
            })),
            "pq:bt2020:clli=1000/400"
        );
        assert_eq!(
            super::hdr_output_value(Some(crate::pipeline::HdrOutputReport {
                transfer: crate::pipeline::HdrTransfer::Hlg,
                primaries: crate::pipeline::HdrPrimaries::DisplayP3,
                clli: None,
                intensity_target_nits: Some(1000.0),
            })),
            "hlg:p3:target=1000"
        );

        // Repeated HDR flags are rejected before reading input.
        for flags in [
            &["--hdr=tonemap", "--hdr=refuse"][..],
            &["--hdr=preserve", "--hdr=tonemap"][..],
            &[
                "--hdr=tonemap",
                "--hdr-hlg-mode=display",
                "--hdr-hlg-mode=scene",
            ][..],
            &[
                "--hdr=tonemap",
                "--hdr-operator=reinhard",
                "--hdr-operator=hable",
            ][..],
            &[
                "--hdr=tonemap",
                "--hdr-reference-white=100",
                "--hdr-reference-white=203",
            ][..],
            &[
                "--hdr=tonemap",
                "--hdr-peak-nits=1000",
                "--hdr-peak-nits=4000",
            ][..],
        ] {
            let mut args: Vec<String> = ["ferrisma", "missing.avif", "out.webp", "8", "8"]
                .map(String::from)
                .to_vec();
            args.extend(flags.iter().map(|flag| (*flag).to_owned()));
            let error = super::run(&args, None).unwrap_err();
            assert_eq!(super::exit_status(&*error), 2, "{flags:?}: {error}");
            assert!(
                error.to_string().contains("may only be given once"),
                "{flags:?}: {error}"
            );
        }
    }

    #[test]
    fn metadata_flags_parse_and_reject_invalid_and_repeated_values() {
        assert_eq!(
            options(OutputFormat::Png).metadata_policy(),
            crate::pipeline::MetadataPolicy::DropAll
        );
        assert_eq!(
            apply_option(options(OutputFormat::Png), "--metadata=drop")
                .unwrap()
                .metadata_policy(),
            crate::pipeline::MetadataPolicy::DropAll
        );
        assert_eq!(
            apply_option(options(OutputFormat::Png), "--metadata=rights")
                .unwrap()
                .metadata_policy(),
            crate::pipeline::MetadataPolicy::RightsOnly
        );
        assert_eq!(
            apply_option(options(OutputFormat::Png), "--metadata=safe")
                .unwrap()
                .metadata_policy(),
            crate::pipeline::MetadataPolicy::KeepSafe
        );
        assert!(apply_option(options(OutputFormat::Png), "--metadata=all").is_err());

        let dup = [
            "ferrisma",
            "missing.jpg",
            "out.png",
            "8",
            "8",
            "--metadata=drop",
            "--metadata=safe",
        ]
        .map(String::from)
        .to_vec();
        let error = super::run(&dup, None).unwrap_err();
        assert_eq!(super::exit_status(&*error), 2);
        assert!(error.to_string().contains("may only be given once"));
    }

    #[test]
    fn sharpen_flags_parse_validate_and_reject_invalid_or_repeated_values() {
        use crate::pipeline::SharpenOptions;

        let defaults = apply_option(options(OutputFormat::WebP), "--sharpen").unwrap();
        assert_eq!(defaults.sharpen(), Some(SharpenOptions::default()));

        // Sub-flags work in any order with or without --sharpen.
        let custom = apply_option(options(OutputFormat::WebP), "--sharpen-threshold=0.05").unwrap();
        let custom = apply_option(custom, "--sharpen-amount=1.25").unwrap();
        let custom = apply_option(custom, "--sharpen-sigma=1.5").unwrap();
        let custom = apply_option(custom, "--sharpen").unwrap();
        assert_eq!(
            custom.sharpen(),
            Some(SharpenOptions::new(1.5, 1.25).with_threshold(0.05))
        );

        assert_eq!(super::sharpen_value(None), "none");
        assert_eq!(
            super::sharpen_value(Some(SharpenOptions::new(1.5, 0.75).with_threshold(0.02))),
            "1.5:0.75:0.02"
        );

        // `--sharpen-threshold=` alone has no effect without enabling sharpen.
        let solo_threshold: Vec<String> = [
            "ferrisma",
            "missing.jpg",
            "out.webp",
            "8",
            "8",
            "--sharpen-threshold=0.05",
        ]
        .map(String::from)
        .to_vec();
        let error = super::run(&solo_threshold, None).unwrap_err();
        assert_eq!(super::exit_status(&*error), 2, "{error}");
        assert!(error.to_string().contains("--sharpen-threshold"), "{error}");

        // Invalid, non-finite, or out-of-range values fail before reading input (exit 2).
        for flags in [
            &["--sharpen-sigma=abc"][..],
            &["--sharpen-amount=xyz"][..],
            &["--sharpen-threshold=nope"][..],
            &["--sharpen-sigma=NaN"][..],
            &["--sharpen-sigma=inf"][..],
            &["--sharpen-sigma=0.1"][..],
            &["--sharpen-sigma=12.0"][..],
            &["--sharpen-amount=0.0"][..],
            &["--sharpen-amount=-0.5"][..],
            &["--sharpen-amount=6.0"][..],
            &["--sharpen", "--sharpen-threshold=-0.1"][..],
            &["--sharpen", "--sharpen-threshold=1.5"][..],
        ] {
            let mut args: Vec<String> = ["ferrisma", "missing.jpg", "out.webp", "8", "8"]
                .map(String::from)
                .to_vec();
            args.extend(flags.iter().map(|flag| (*flag).to_owned()));
            let error = super::run(&args, None).unwrap_err();
            assert_eq!(super::exit_status(&*error), 2, "{flags:?}: {error}");
        }

        // Repeated flags are rejected before reading input.
        for flags in [
            &["--sharpen", "--sharpen"][..],
            &["--sharpen-sigma=1.0", "--sharpen-sigma=2.0"][..],
            &["--sharpen-amount=0.5", "--sharpen-amount=1.0"][..],
            &[
                "--sharpen",
                "--sharpen-threshold=0.0",
                "--sharpen-threshold=0.1",
            ][..],
        ] {
            let mut args: Vec<String> = ["ferrisma", "missing.jpg", "out.webp", "8", "8"]
                .map(String::from)
                .to_vec();
            args.extend(flags.iter().map(|flag| (*flag).to_owned()));
            let error = super::run(&args, None).unwrap_err();
            assert_eq!(super::exit_status(&*error), 2, "{flags:?}: {error}");
            assert!(
                error.to_string().contains("may only be given once"),
                "{flags:?}: {error}"
            );
        }
    }

    #[test]
    fn composite_flags_parse_validate_and_reject_invalid_or_orphan_values() {
        use crate::pipeline::{CompositeGravity, CompositeLayer, CompositeSource, ImageFormat};

        // Modifiers work in any order relative to `--composite=`.
        let parsed = apply_option(options(OutputFormat::WebP), "--composite-opacity=0.6").unwrap();
        let parsed = apply_option(parsed, "--composite-offset=-12,8").unwrap();
        let parsed = apply_option(parsed, "--composite-gravity=bottom-right").unwrap();
        let parsed = apply_option(parsed, "--composite=mark.png").unwrap();
        assert_eq!(
            parsed.composites(),
            &[CompositeLayer::new(CompositeSource::path_with_format(
                "mark.png",
                ImageFormat::Png,
            ))
            .with_gravity(CompositeGravity::BottomRight)
            .with_offset(-12, 8)
            .with_opacity(0.6)]
        );

        // All 9 gravity names parse cleanly.
        for (name, expected) in [
            ("top-left", CompositeGravity::TopLeft),
            ("top", CompositeGravity::Top),
            ("top-right", CompositeGravity::TopRight),
            ("left", CompositeGravity::Left),
            ("center", CompositeGravity::Center),
            ("right", CompositeGravity::Right),
            ("bottom-left", CompositeGravity::BottomLeft),
            ("bottom", CompositeGravity::Bottom),
            ("bottom-right", CompositeGravity::BottomRight),
        ] {
            let opts = apply_option(
                options(OutputFormat::WebP),
                &format!("--composite-gravity={name}"),
            )
            .unwrap();
            assert_eq!(opts.composites()[0].gravity(), expected);
        }

        // Orphan modifiers without `--composite=` are refused before reading input (exit 2).
        for flag in [
            "--composite-gravity=center",
            "--composite-offset=1,2",
            "--composite-opacity=0.5",
        ] {
            let args: Vec<String> = ["ferrisma", "missing.jpg", "out.webp", "8", "8", flag]
                .map(String::from)
                .to_vec();
            let error = super::run(&args, None).unwrap_err();
            assert_eq!(super::exit_status(&*error), 2, "{flag}: {error}");
            assert!(error.to_string().contains("--composite"), "{error}");
        }

        // Invalid values fail before reading input (exit 2).
        for flags in [
            &["--composite="][..],
            &["--composite=mark.bmp"][..],
            &["--composite=mark.png", "--composite-gravity=middle"][..],
            &["--composite=mark.png", "--composite-offset=10"][..],
            &["--composite=mark.png", "--composite-offset=10,20,30"][..],
            &["--composite=mark.png", "--composite-offset=a,b"][..],
            &["--composite=mark.png", "--composite-opacity=NaN"][..],
            &["--composite=mark.png", "--composite-opacity=inf"][..],
            &["--composite=mark.png", "--composite-opacity=-0.01"][..],
            &["--composite=mark.png", "--composite-opacity=1.01"][..],
            &["--composite=mark.png", "--composite-opacity=1.00000001"][..],
        ] {
            let mut args: Vec<String> = ["ferrisma", "missing.jpg", "out.webp", "8", "8"]
                .map(String::from)
                .to_vec();
            args.extend(flags.iter().map(|flag| (*flag).to_owned()));
            let error = super::run(&args, None).unwrap_err();
            assert_eq!(super::exit_status(&*error), 2, "{flags:?}: {error}");
        }

        // Repeated flags fail before reading input (exit 2).
        for flags in [
            &["--composite=a.png", "--composite=b.png"][..],
            &[
                "--composite=a.png",
                "--composite-gravity=center",
                "--composite-gravity=top",
            ][..],
            &[
                "--composite=a.png",
                "--composite-offset=1,2",
                "--composite-offset=3,4",
            ][..],
            &[
                "--composite=a.png",
                "--composite-opacity=0.5",
                "--composite-opacity=0.8",
            ][..],
        ] {
            let mut args: Vec<String> = ["ferrisma", "missing.jpg", "out.webp", "8", "8"]
                .map(String::from)
                .to_vec();
            args.extend(flags.iter().map(|flag| (*flag).to_owned()));
            let error = super::run(&args, None).unwrap_err();
            assert_eq!(super::exit_status(&*error), 2, "{flags:?}: {error}");
            assert!(
                error.to_string().contains("may only be given once"),
                "{flags:?}: {error}"
            );
        }
    }

    #[test]
    fn extend_flags_parse_validate_and_reject_invalid_or_repeated_values() {
        use crate::pipeline::{ExtendBackground, ExtendOptions};

        // Single `<all>` shorthand.
        let uniform = apply_option(options(OutputFormat::Png), "--extend=16").unwrap();
        assert_eq!(uniform.extend(), Some(ExtendOptions::uniform(16)));

        // Four-value `<top,right,bottom,left>` + hex / named / edge backgrounds in any order.
        let custom = apply_option(options(OutputFormat::Png), "--extend-background=#f80").unwrap();
        let custom = apply_option(custom, "--extend=1,2,3,4").unwrap();
        assert_eq!(
            custom.extend(),
            Some(
                ExtendOptions::new(1, 2, 3, 4)
                    .with_background(ExtendBackground::rgb(0xff, 0x88, 0x00))
            )
        );

        let edge = apply_option(options(OutputFormat::Png), "--extend=5").unwrap();
        let edge = apply_option(edge, "--extend-background=edge").unwrap();
        assert_eq!(
            edge.extend(),
            Some(ExtendOptions::uniform(5).with_background(ExtendBackground::Edge))
        );

        let transparent = apply_option(options(OutputFormat::Png), "--extend=5").unwrap();
        let transparent = apply_option(transparent, "--extend-background=transparent").unwrap();
        assert_eq!(
            transparent.extend(),
            Some(ExtendOptions::uniform(5).with_background(ExtendBackground::transparent()))
        );

        assert_eq!(super::extend_value(None), "none");
        assert_eq!(
            super::extend_value(Some(
                ExtendOptions::new(1, 2, 3, 4).with_background(ExtendBackground::Edge)
            )),
            "1,2,3,4:edge"
        );
        assert_eq!(
            super::extend_value(Some(
                ExtendOptions::new(1, 2, 3, 4).with_background(ExtendBackground::rgba(1, 2, 3, 4))
            )),
            "1,2,3,4:#01020304"
        );

        // `--extend-background=` alone without `--extend=` is refused before reading input.
        let solo_bg: Vec<String> = [
            "ferrisma",
            "missing.png",
            "out.png",
            "8",
            "8",
            "--extend-background=white",
        ]
        .map(String::from)
        .to_vec();
        let error = super::run(&solo_bg, None).unwrap_err();
        assert_eq!(super::exit_status(&*error), 2, "{error}");
        assert!(error.to_string().contains("--extend-background"), "{error}");

        // Malformed `--extend=` / `--extend-background=` / overflow fail before reading input (exit 2).
        for flags in [
            &["--extend="][..],
            &["--extend=1,2"][..],
            &["--extend=1,2,3"][..],
            &["--extend=1,2,3,4,5"][..],
            &["--extend=-1"][..],
            &["--extend=abc"][..],
            &["--extend=4294967295,0,1,0"][..],
            &["--extend=4294967290,0,0,0"][..],
            &["--fit=fill", "--extend=4294967290,0,0,0"][..],
            &["--fit=cover", "--extend=4294967290,0,0,0"][..],
            &["--extend=4", "--extend-background=red"][..],
            &["--extend=4", "--extend-background=ffffff"][..],
            &["--extend=4", "--extend-background=#12345"][..],
            &["--extend=4", "--extend-background=#ggg"][..],
        ] {
            let mut args: Vec<String> = ["ferrisma", "missing.png", "out.png", "8", "8"]
                .map(String::from)
                .to_vec();
            args.extend(flags.iter().map(|flag| (*flag).to_owned()));
            let error = super::run(&args, None).unwrap_err();
            assert_eq!(super::exit_status(&*error), 2, "{flags:?}: {error}");
        }

        // Repeated flags are rejected before reading input.
        for flags in [
            &["--extend=4", "--extend=8"][..],
            &[
                "--extend=4",
                "--extend-background=black",
                "--extend-background=white",
            ][..],
        ] {
            let mut args: Vec<String> = ["ferrisma", "missing.png", "out.png", "8", "8"]
                .map(String::from)
                .to_vec();
            args.extend(flags.iter().map(|flag| (*flag).to_owned()));
            let error = super::run(&args, None).unwrap_err();
            assert_eq!(super::exit_status(&*error), 2, "{flags:?}: {error}");
            assert!(
                error.to_string().contains("may only be given once"),
                "{flags:?}: {error}"
            );
        }
    }

    #[test]
    fn geometry_transform_flags_parse_and_reject_invalid_angles_or_repeats() {
        use crate::pipeline::Rotation;

        assert_eq!(options(OutputFormat::WebP).rotation(), Rotation::None);
        assert!(!options(OutputFormat::WebP).flip());
        assert!(!options(OutputFormat::WebP).flop());

        for (flag, expected) in [
            ("--rotate=0", Rotation::None),
            ("--rotate=90", Rotation::Deg90),
            ("--rotate=180", Rotation::Deg180),
            ("--rotate=270", Rotation::Deg270),
        ] {
            let parsed = apply_option(options(OutputFormat::WebP), flag).unwrap();
            assert_eq!(parsed.rotation(), expected, "{flag}");
        }

        let combined = apply_option(options(OutputFormat::WebP), "--rotate=90").unwrap();
        let combined = apply_option(combined, "--flip").unwrap();
        let combined = apply_option(combined, "--flop").unwrap();
        assert_eq!(combined.rotation(), Rotation::Deg90);
        assert!(combined.flip());
        assert!(combined.flop());

        // Non-orthogonal or malformed angles are rejected with exit 2 (no silent approximation).
        for bad in [
            "--rotate=45",
            "--rotate=-90",
            "--rotate=360",
            "--rotate=90.0",
            "--rotate=abc",
            "--rotate=",
            "--rotate",
        ] {
            let args: Vec<String> = ["ferrisma", "missing.jpg", "out.webp", "8", "8", bad]
                .map(String::from)
                .to_vec();
            let error = super::run(&args, None).unwrap_err();
            assert_eq!(super::exit_status(&*error), 2, "{bad}: {error}");
        }

        // Repeated flags are rejected before reading input.
        for flags in [
            &["--rotate=90", "--rotate=180"][..],
            &["--flip", "--flip"][..],
            &["--flop", "--flop"][..],
        ] {
            let mut args: Vec<String> = ["ferrisma", "missing.jpg", "out.webp", "8", "8"]
                .map(String::from)
                .to_vec();
            args.extend(flags.iter().map(|flag| (*flag).to_owned()));
            let error = super::run(&args, None).unwrap_err();
            assert_eq!(super::exit_status(&*error), 2, "{flags:?}: {error}");
            assert!(
                error.to_string().contains("may only be given once"),
                "{flags:?}: {error}"
            );
        }
    }
}
