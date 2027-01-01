//! PNG lanes (issue #857): the `ferrisma-png` decoder against the independent
//! `png` crate (`png_decode`), and the engine's PNG input with PNG, JPEG, and
//! WebP output under every [`MetadataPolicy`] (`transcode_png`).
//!
//! Every PNG chunk carries a CRC-32 and the pixel stream ends in an Adler-32,
//! so a plain byte mutation is almost always refused before the code behind
//! the checksums runs. [`PngFraming`] repairs them in the driver. The decoder
//! itself is never changed for fuzzing.

use std::borrow::Cow;
use std::convert::Infallible;
use std::io::Cursor;
use std::ops::Range;

use ferrisma::pipeline::{
    ChromaSubsampling, FlattenOptions, HdrPolicy, ImageFormat, InputProfilePolicy,
    InspectionLimits, JpegOptions, JpegScanMode, MetadataPolicy, Output, OutputFormat,
    OutputGeometry, OutputSettings, ProcessingError, ResizeFit, ResizeOptions, TransformOptions,
    inspect, transcode,
};
use ferrisma_png::{
    ColorType, DecodedRow, Error as PngError, InterlaceMethod, OutputFormat as PngSamples,
    PngMetadata, PngXmp, chunk::chunk_crc, decode_adam7_rows, decode_streaming_rows,
    inflate_bounded, parse_metadata,
};

use super::{
    MAX_INPUT_BYTES, MAX_INPUT_PIXELS, MAX_OUTPUT_BYTES, assert_inspect_output,
    assert_not_internal, threads_count,
};

/// Pixel cap of the direct decoder target: 512x512, small enough for many
/// executions per second and large enough for rows beyond every SIMD width.
const PNG_DECODE_MAX_PIXELS: u64 = 512 * 512;
/// Decompressed `iCCP` and XMP cap of the direct decoder target.
const PNG_DECODE_MAX_METADATA: usize = 64 * 1024;
/// Engine-managed memory of the `transcode_png` lane: a full Adam7 frame of
/// one million 16-bit RGBA pixels (8 MB) plus the rows around it.
const PNG_LANE_MAX_MANAGED_BYTES: usize = 16 * 1024 * 1024;
/// Longest edge of the `transcode_png` geometry that keeps a small input's size.
const PNG_LANE_INSIDE_EDGE: u32 = 256;

const PNG_SIGNATURE_LEN: usize = 8;

/// How the driver prepares the PNG bytes that follow the control byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PngFraming {
    /// Decode the bytes exactly as they are: a PNG file is a valid seed, and
    /// the checksum refusals stay reachable.
    Verbatim,
    /// Recompute the CRC-32 of every chunk.
    RepairedCrcs,
    /// [`Self::RepairedCrcs`], and the `IDAT` payloads are filtered scanlines
    /// that the driver wraps into a valid zlib stream of stored blocks. A
    /// mutation then changes filter types and samples directly.
    StoredIdat,
    /// [`Self::StoredIdat`], and the `iCCP` and compressed `iTXt` payloads are
    /// wrapped in the same way.
    StoredAll,
}

impl PngFraming {
    fn from_bits(bits: u8) -> Self {
        match bits & 3 {
            0 => Self::Verbatim,
            1 => Self::RepairedCrcs,
            2 => Self::StoredIdat,
            _ => Self::StoredAll,
        }
    }
}

/// Zlib header of a stream whose blocks the driver stores uncompressed.
const ZLIB_STORED_HEADER: [u8; 2] = [0x78, 0x01];

/// Adler-32 over the parts pushed so far (RFC 1950).
struct Adler32 {
    a: u32,
    b: u32,
}

impl Adler32 {
    const MODULUS: u32 = 65_521;

    fn new() -> Self {
        Self { a: 1, b: 0 }
    }

    fn push(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.a = (self.a + u32::from(byte)) % Self::MODULUS;
            self.b = (self.b + self.a) % Self::MODULUS;
        }
    }

    fn finish(&self) -> [u8; 4] {
        (self.b << 16 | self.a).to_be_bytes()
    }
}

/// Append `payload` as non-final stored deflate blocks (RFC 1951 §3.2.4).
fn push_stored_blocks(out: &mut Vec<u8>, payload: &[u8]) {
    for block in payload.chunks(usize::from(u16::MAX)) {
        let len = u16::try_from(block.len()).expect("chunked to u16");
        out.push(0);
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(block);
    }
}

/// Append the empty final stored block and the stream's Adler-32.
fn push_stored_end(out: &mut Vec<u8>, adler: &Adler32) {
    out.extend_from_slice(&[1, 0, 0, 0xFF, 0xFF]);
    out.extend_from_slice(&adler.finish());
}

fn stored_zlib(payload: &[u8]) -> Vec<u8> {
    let mut out = ZLIB_STORED_HEADER.to_vec();
    let mut adler = Adler32::new();
    adler.push(payload);
    push_stored_blocks(&mut out, payload);
    push_stored_end(&mut out, &adler);
    out
}

/// Length of the prefix before the zlib stream of an `iCCP` or compressed
/// `iTXt` payload; `None` when the payload has no such stream.
fn zlib_payload_offset(kind: [u8; 4], payload: &[u8]) -> Option<usize> {
    let nul_after = |from: usize| {
        payload
            .get(from..)?
            .iter()
            .position(|&byte| byte == 0)
            .map(|at| from + at)
    };
    let keyword = nul_after(0)?;
    let offset = match &kind {
        // Profile name, NUL, compression method.
        b"iCCP" => keyword + 2,
        // Keyword, NUL, compression flag and method, language tag, NUL,
        // translated keyword, NUL.
        b"iTXt" if payload.get(keyword + 1) == Some(&1) => {
            nul_after(nul_after(keyword + 3)? + 1)? + 1
        }
        _ => return None,
    };
    (offset <= payload.len()).then_some(offset)
}

/// One chunk of the input, without its length and CRC fields.
struct RawChunk<'a> {
    kind: [u8; 4],
    payload: &'a [u8],
}

/// Split the chunk stream after the signature. The second part is whatever
/// does not form a complete chunk; it is kept so truncation stays reachable.
fn split_chunks(mut rest: &[u8]) -> (Vec<RawChunk<'_>>, &[u8]) {
    let mut chunks = Vec::new();
    while let Some((header, after)) = rest.split_first_chunk::<8>() {
        let len = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as usize;
        let Some(end) = len.checked_add(4).filter(|&end| end <= after.len()) else {
            break;
        };
        chunks.push(RawChunk {
            kind: [header[4], header[5], header[6], header[7]],
            payload: &after[..len],
        });
        rest = &after[end..];
    }
    (chunks, rest)
}

fn push_chunk(out: &mut Vec<u8>, kind: [u8; 4], payload: &[u8]) {
    let len = u32::try_from(payload.len()).expect("bounded by the input cap");
    out.extend_from_slice(&len.to_be_bytes());
    let crc_start = out.len();
    out.extend_from_slice(&kind);
    out.extend_from_slice(payload);
    let crc = chunk_crc(&out[crc_start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

/// Apply `framing` to `bytes`.
pub fn prepare_png(bytes: &[u8], framing: PngFraming) -> Cow<'_, [u8]> {
    if framing == PngFraming::Verbatim || bytes.len() < PNG_SIGNATURE_LEN {
        return Cow::Borrowed(bytes);
    }
    let (signature, rest) = bytes.split_at(PNG_SIGNATURE_LEN);
    let (chunks, tail) = split_chunks(rest);
    let stores_idat = framing != PngFraming::RepairedCrcs;
    let idat = |chunk: &RawChunk<'_>| &chunk.kind == b"IDAT";
    let first_idat = chunks.iter().position(idat);
    let last_idat = chunks.iter().rposition(idat);

    let mut out = Vec::with_capacity(bytes.len() + 64);
    out.extend_from_slice(signature);
    let mut adler = Adler32::new();
    for (index, chunk) in chunks.iter().enumerate() {
        if stores_idat && idat(chunk) {
            // One zlib stream over all IDAT chunks, split where the input
            // splits it, so the chunk boundaries stay part of the input.
            let mut payload = Vec::with_capacity(chunk.payload.len() + 16);
            if first_idat == Some(index) {
                payload.extend_from_slice(&ZLIB_STORED_HEADER);
            }
            adler.push(chunk.payload);
            push_stored_blocks(&mut payload, chunk.payload);
            if last_idat == Some(index) {
                push_stored_end(&mut payload, &adler);
            }
            push_chunk(&mut out, chunk.kind, &payload);
        } else if framing == PngFraming::StoredAll
            && let Some(offset) = zlib_payload_offset(chunk.kind, chunk.payload)
        {
            let mut payload = chunk.payload[..offset].to_vec();
            payload.extend_from_slice(&stored_zlib(&chunk.payload[offset..]));
            push_chunk(&mut out, chunk.kind, &payload);
        } else {
            push_chunk(&mut out, chunk.kind, chunk.payload);
        }
    }
    out.extend_from_slice(tail);
    Cow::Owned(out)
}

/// Samples of a completed `ferrisma-png` decode, 16-bit samples big-endian as
/// the oracle writes them.
struct PngPixels {
    width: u32,
    rows: Range<u32>,
    format: PngSamples,
    samples: Vec<u8>,
}

/// Whether the oracle could judge a PNG that `ferrisma-png` decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PngOracle {
    /// Both decoders returned the same samples.
    Matched,
    /// The `png` crate refused the file, so there is nothing to compare.
    Refused,
}

/// Rows the direct target asks for. The decoder validates the whole image
/// whatever the range; partial ranges cover its skip and delivery logic.
fn rows_from_bits(bits: u8, height: u32) -> Range<u32> {
    match bits & 3 {
        0 => 0..height,
        1 => 0..height.div_ceil(2),
        2 => height / 3..height - height / 3,
        _ => height - 1..height,
    }
}

fn decode_rows(
    bytes: &[u8],
    meta: &PngMetadata<'_>,
    rows: Range<u32>,
) -> Result<PngPixels, PngError> {
    let format = PngSamples::from_metadata(meta);
    let row_samples = meta.ihdr.width as usize * format.channels();
    let mut samples = Vec::new();
    let mut next_row = rows.start;
    let sink = |y: u32, row: DecodedRow<'_>| -> Result<(), Infallible> {
        assert_eq!(y, next_row, "rows arrive in order, each once");
        next_row += 1;
        match row {
            DecodedRow::U8(row) => {
                assert!(!format.is_16bit());
                assert_eq!(row.len(), row_samples);
                samples.extend_from_slice(row);
            }
            DecodedRow::U16(row) => {
                assert!(format.is_16bit());
                assert_eq!(row.len(), row_samples);
                samples.extend(row.iter().flat_map(|sample| sample.to_be_bytes()));
            }
        }
        Ok(())
    };
    let result = match meta.ihdr.interlace {
        InterlaceMethod::None => decode_streaming_rows(bytes, meta, rows.clone(), sink),
        InterlaceMethod::Adam7 => decode_adam7_rows(
            bytes,
            meta,
            rows.clone(),
            |len| Ok(vec![0; len]),
            |len| Ok(vec![0; len]),
            sink,
        ),
    };
    match result {
        Ok(()) => {
            assert_eq!(next_row, rows.end, "a successful decode delivers every row");
            Ok(PngPixels {
                width: meta.ihdr.width,
                rows,
                format,
                samples,
            })
        }
        Err(ferrisma_png::DecodeError::Png(error)) => Err(error),
        Err(ferrisma_png::DecodeError::Callback(never)) => match never {},
    }
}

/// Reading a PNG never reports an encoder-side error.
fn assert_reader_error(error: &PngError) {
    assert!(
        !matches!(
            error,
            PngError::InvalidOptions(_) | PngError::OutputLimit { .. }
        ),
        "the PNG reader reported a writer error: {error:?}"
    );
}

/// The file as the oracle needs it. Below 16 bits a decoder masks the unused
/// high bits of a `tRNS` value (ISO/IEC 15948 §11.3.2.1). The `png` crate only
/// drops the high byte, so a 1-, 2-, or 4-bit gray image with other bits set in
/// the low byte would look like a finding. It gets the masked value instead.
fn oracle_input<'a>(bytes: &'a [u8], meta: &PngMetadata<'_>) -> Cow<'a, [u8]> {
    let depth = meta.ihdr.bit_depth;
    if meta.ihdr.color_type != ColorType::Grayscale || depth >= 8 || meta.trns.is_none() {
        return Cow::Borrowed(bytes);
    }
    let (signature, rest) = bytes.split_at(PNG_SIGNATURE_LEN);
    let (chunks, tail) = split_chunks(rest);
    let mut out = signature.to_vec();
    for chunk in chunks {
        match (&chunk.kind, chunk.payload) {
            (b"tRNS", &[_, low]) => push_chunk(&mut out, chunk.kind, &[0, low & !(0xFF << depth)]),
            _ => push_chunk(&mut out, chunk.kind, chunk.payload),
        }
    }
    out.extend_from_slice(tail);
    Cow::Owned(out)
}

/// Compare `pixels` with the `png` crate's decode of the same file.
fn compare_with_oracle(bytes: &[u8], meta: &PngMetadata<'_>, pixels: &PngPixels) -> PngOracle {
    let bytes = oracle_input(bytes, meta);
    let height = meta.ihdr.height;
    let mut decoder = png::Decoder::new(Cursor::new(&bytes[..]));
    // Only samples are compared; ancillary chunks are not the oracle's job.
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    decoder.set_transformations(png::Transformations::EXPAND);
    let Ok(mut reader) = decoder.read_info() else {
        return PngOracle::Refused;
    };
    let size = reader.output_buffer_size().expect("bounded by the pixels");
    let mut expected = vec![0; size];
    let Ok(info) = reader.next_frame(&mut expected) else {
        return PngOracle::Refused;
    };
    assert_eq!((info.width, info.height), (pixels.width, height));
    assert_eq!(
        info.bit_depth == png::BitDepth::Sixteen,
        pixels.format.is_16bit()
    );
    assert_eq!(info.color_type.samples(), pixels.format.channels());
    let range =
        pixels.rows.start as usize * info.line_size..pixels.rows.end as usize * info.line_size;
    let expected = &expected[range];
    assert_eq!(pixels.samples.len(), expected.len());
    if pixels.samples != expected {
        let at = (0..expected.len())
            .find(|&at| pixels.samples[at] != expected[at])
            .expect("the samples differ");
        panic!(
            "sample byte {at} of rows {:?} ({:?}, width {}): ferrisma-png {}, png {}",
            pixels.rows, pixels.format, pixels.width, pixels.samples[at], expected[at]
        );
    }
    PngOracle::Matched
}

/// Decode `bytes` with `ferrisma-png` and, on success, with the oracle.
///
/// # Errors
/// The refusal of `ferrisma-png`, which is an expected outcome.
///
/// # Panics
/// When a cap or a row invariant is violated, or the samples differ.
pub fn check_png_decode(
    bytes: &[u8],
    max_pixels: u64,
    rows_bits: u8,
) -> Result<PngOracle, PngError> {
    let result = check_png_decode_inner(bytes, max_pixels, rows_bits);
    if let Err(error) = &result {
        assert_reader_error(error);
    }
    result
}

fn check_png_decode_inner(
    bytes: &[u8],
    max_pixels: u64,
    rows_bits: u8,
) -> Result<PngOracle, PngError> {
    let meta = parse_metadata(bytes, max_pixels, PNG_DECODE_MAX_METADATA)?;
    let height = meta.ihdr.height;
    assert!(u64::from(meta.ihdr.width) * u64::from(height) <= max_pixels);
    if let Some(icc) = &meta.iccp {
        assert!(icc.len() <= PNG_DECODE_MAX_METADATA);
    }
    if let Some(PngXmp::Compressed(stream)) = meta.xmp {
        match inflate_bounded(stream, PNG_DECODE_MAX_METADATA) {
            Ok(xmp) => assert!(xmp.len() <= PNG_DECODE_MAX_METADATA),
            Err(error) => assert_reader_error(&error),
        }
    }
    let pixels = decode_rows(bytes, &meta, rows_from_bits(rows_bits, height))?;
    Ok(compare_with_oracle(bytes, &meta, &pixels))
}

/// The direct PNG decoder lane. One control byte, then PNG bytes:
///
/// - bits 0–1: [`PngFraming`] (verbatim, repaired CRCs, stored `IDAT`, stored
///   `IDAT` and metadata streams);
/// - bits 2–3: requested rows: all, the first half, the middle third, the last;
/// - bits 4–7: unused, and ignored.
///
/// Returns `None` for a missing control byte or an oversized input.
pub fn run_png_decode_case(bytes: &[u8]) -> Option<Result<PngOracle, PngError>> {
    let (&control, png) = bytes.split_first()?;
    if png.is_empty() || png.len() > MAX_INPUT_BYTES {
        return None;
    }
    let png = prepare_png(png, PngFraming::from_bits(control));
    Some(check_png_decode(&png, PNG_DECODE_MAX_PIXELS, control >> 2))
}

/// What the `transcode_png` lane asked for, so the target can check the result.
#[derive(Clone, Debug)]
pub struct PngLaneRequest {
    /// Requested output format.
    pub output_format: OutputFormat,
    /// Requested metadata policy.
    pub metadata_policy: MetadataPolicy,
    /// Requested size: exactly 64x64, or the input's own inside 256x256.
    pub exact: bool,
    options: TransformOptions,
}

/// The engine lane for PNG input. One control byte, then PNG bytes:
///
/// - bits 0–1: [`PngFraming`], as in [`run_png_decode_case`];
/// - bits 2–3: output PNG (0), baseline JPEG (1), WebP (2), or progressive
///   4:4:4 JPEG with alpha flattened onto white (3; 1 refuses alpha);
/// - bits 4–5: [`MetadataPolicy::DropAll`] (0), `RightsOnly` (1), `KeepSafe`
///   (2), or `KeepSafe` with [`HdrPolicy::Preserve`] (3);
/// - bit 6: [`InputProfilePolicy::AssumeSrgbIfMissing`] (0) or
///   `UseRenderedIcc` (1);
/// - bit 7: 64x64 output (0), or inside 256x256 without enlargement (1), which
///   keeps a small input's size and its alpha edges.
///
/// Returns `None` for a missing control byte or an oversized input.
pub fn run_png_case(bytes: &[u8]) -> Option<(PngLaneRequest, Result<Output, ProcessingError>)> {
    let (&control, png) = bytes.split_first()?;
    if png.is_empty() || png.len() > MAX_INPUT_BYTES {
        return None;
    }
    let png = prepare_png(png, PngFraming::from_bits(control));
    let request = png_lane_request(control);
    let result = transcode(&png, ImageFormat::Png, &request.options);
    Some((request, result))
}

fn png_lane_request(control: u8) -> PngLaneRequest {
    let (output, flatten) = match (control >> 2) & 3 {
        0 => (OutputSettings::default_for(OutputFormat::Png), None),
        1 => (OutputSettings::Jpeg(JpegOptions::default()), None),
        2 => (OutputSettings::default_for(OutputFormat::WebP), None),
        _ => (
            OutputSettings::Jpeg(
                JpegOptions::default()
                    .with_chroma(ChromaSubsampling::Yuv444)
                    .with_scan_mode(JpegScanMode::Progressive),
            ),
            Some(FlattenOptions::white()),
        ),
    };
    let (metadata_policy, hdr_policy) = match (control >> 4) & 3 {
        0 => (MetadataPolicy::DropAll, HdrPolicy::Refuse),
        1 => (MetadataPolicy::RightsOnly, HdrPolicy::Refuse),
        2 => (MetadataPolicy::KeepSafe, HdrPolicy::Refuse),
        _ => (MetadataPolicy::KeepSafe, HdrPolicy::Preserve),
    };
    let profile_policy = if control & 0x40 == 0 {
        InputProfilePolicy::AssumeSrgbIfMissing
    } else {
        InputProfilePolicy::UseRenderedIcc
    };
    let exact = control & 0x80 == 0;
    let geometry = if exact {
        OutputGeometry::Exact {
            width: 64,
            height: 64,
        }
    } else {
        OutputGeometry::Resize(
            ResizeOptions::default()
                .with_width(PNG_LANE_INSIDE_EDGE)
                .with_height(PNG_LANE_INSIDE_EDGE)
                .with_fit(ResizeFit::Inside)
                .with_without_enlargement(true),
        )
    };
    let output_format = output.format();
    PngLaneRequest {
        output_format,
        metadata_policy,
        exact,
        options: TransformOptions::new(geometry)
            .with_output(output)
            .with_flatten(flatten)
            .with_metadata_policy(metadata_policy)
            .with_hdr_policy(hdr_policy)
            .with_profile_policy(profile_policy)
            .with_transform_threads(threads_count(2))
            .with_max_input_bytes(MAX_INPUT_BYTES)
            .with_max_input_pixels(MAX_INPUT_PIXELS)
            .with_max_output_bytes(MAX_OUTPUT_BYTES)
            .with_max_managed_bytes(PNG_LANE_MAX_MANAGED_BYTES),
    }
}

fn input_format(output: OutputFormat) -> ImageFormat {
    match output {
        OutputFormat::Png => ImageFormat::Png,
        OutputFormat::Jpeg => ImageFormat::Jpeg,
        OutputFormat::WebP => ImageFormat::WebP,
        // `OutputFormat` is non-exhaustive (ADR-0040).
        other => panic!("the PNG lane does not write {other:?}"),
    }
}

/// Checks a successful `transcode_png` output by reading it back.
///
/// # Panics
/// When the output breaks a limit or the requested size, when the engine does
/// not read its own output back with the same metadata, or when a PNG output
/// differs between `ferrisma-png` and the oracle.
pub fn assert_png_lane_output(request: &PngLaneRequest, output: &Output) {
    assert_eq!(output.format, request.output_format);
    assert!(!output.bytes.is_empty() && output.bytes.len() <= MAX_OUTPUT_BYTES);
    assert_eq!(output.report.decoder_requests, 1);
    if request.exact {
        assert_eq!((output.width, output.height), (64, 64));
    } else {
        let edge = 1..=PNG_LANE_INSIDE_EDGE;
        assert!(edge.contains(&output.width) && edge.contains(&output.height));
    }
    let preserved = output.report.preserved_metadata;
    if request.metadata_policy == MetadataPolicy::DropAll {
        assert!(preserved.is_empty(), "DropAll preserved {preserved:?}");
    }

    let format = input_format(output.format);
    let limits = InspectionLimits::default()
        .with_max_input_bytes(MAX_OUTPUT_BYTES)
        .with_max_input_pixels(MAX_INPUT_PIXELS);
    let header = inspect(&output.bytes, format, &limits)
        .unwrap_or_else(|error| panic!("the engine's {format:?} output does not parse: {error}"));
    assert_eq!(
        (header.width, header.height),
        (output.width, output.height),
        "the output is upright at the reported size"
    );
    if output.format == OutputFormat::Png {
        let oracle = check_png_decode(&output.bytes, MAX_INPUT_PIXELS, 0)
            .unwrap_or_else(|error| panic!("the engine's PNG output does not decode: {error}"));
        assert_eq!(oracle, PngOracle::Matched, "the oracle refused the output");
    }
    // The report names what was written: a second run finds exactly that.
    let profile_policy = if header.rendered_icc.is_some() {
        InputProfilePolicy::UseRenderedIcc
    } else {
        InputProfilePolicy::AssumeSrgbIfMissing
    };
    let options = request.options.clone().with_profile_policy(profile_policy);
    let reread = transcode(&output.bytes, format, &options)
        .unwrap_or_else(|error| panic!("the engine's {format:?} output does not decode: {error}"));
    assert_eq!(reread.report.preserved_metadata, preserved);
}

/// Runs the full `png_decode` target body.
///
/// # Panics
/// On any violated decoder invariant or a sample mismatch with the oracle.
pub fn fuzz_png_decode(bytes: &[u8]) {
    // A refusal is an expected outcome, already checked by the driver.
    let _refusal = run_png_decode_case(bytes);
}

/// Runs the full `transcode_png` target body: header inspection, then the
/// transcode.
///
/// # Panics
/// On `ProcessingErrorKind::Internal` or any violated output invariant.
pub fn fuzz_transcode_png(bytes: &[u8]) {
    if let Some((&control, png)) = bytes.split_first()
        && !png.is_empty()
        && png.len() <= MAX_INPUT_BYTES
    {
        let limits = InspectionLimits::default()
            .with_max_input_bytes(2 * MAX_INPUT_BYTES)
            .with_max_input_pixels(MAX_INPUT_PIXELS);
        let png = prepare_png(png, PngFraming::from_bits(control));
        match inspect(&png, ImageFormat::Png, &limits) {
            Ok(meta) => assert_inspect_output(&meta),
            Err(error) => assert_not_internal(&error),
        }
    }
    match run_png_case(bytes) {
        Some((request, Ok(output))) => assert_png_lane_output(&request, &output),
        Some((_, Err(error))) => assert_not_internal(&error),
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferrisma::pipeline::ProcessingErrorKind;

    const TRNS_PALETTE: &[u8] = include_bytes!(
        "../../codecs/libavif-rs/upstream/libavif/tests/data/circle-trns-after-plte.png"
    );
    const DRAW_POINTS: &[u8] =
        include_bytes!("../../codecs/libavif-rs/upstream/libavif/tests/data/draw_points.png");
    const ICC_EXIF: &[u8] = include_bytes!(
        "../../codecs/libavif-rs/upstream/libavif/tests/data/paris_icc_exif_xmp_at_end.png"
    );

    fn framed(control: u8, png: &[u8]) -> Vec<u8> {
        let mut bytes = vec![control];
        bytes.extend_from_slice(png);
        bytes
    }

    /// An 8-bit gray PNG for the stored framings: `rows` are raw scanlines,
    /// split into two `IDAT` chunks, and every CRC is wrong.
    fn raw_gray_png(width: u32, height: u32, interlace: u8, rows: &[u8]) -> Vec<u8> {
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&width.to_be_bytes());
        ihdr.extend_from_slice(&height.to_be_bytes());
        ihdr.extend_from_slice(&[8, 0, 0, 0, interlace]);
        let (first, second) = rows.split_at(rows.len() / 2);
        let mut png = ferrisma_png::PNG_SIGNATURE.to_vec();
        for (kind, payload) in [
            (b"IHDR", ihdr.as_slice()),
            (b"IDAT", first),
            (b"IDAT", second),
            (b"IEND", &[]),
        ] {
            png.extend_from_slice(&u32::try_from(payload.len()).unwrap().to_be_bytes());
            png.extend_from_slice(kind);
            png.extend_from_slice(payload);
            png.extend_from_slice(&[0; 4]);
        }
        png
    }

    #[test]
    fn decoder_lane_matches_the_oracle_on_real_files_and_row_ranges() {
        for png in [TRNS_PALETTE, DRAW_POINTS, ICC_EXIF] {
            for framing in [0, 1] {
                for rows in 0..4_u8 {
                    let result = run_png_decode_case(&framed(framing | rows << 2, png)).unwrap();
                    assert_eq!(result, Ok(PngOracle::Matched));
                }
            }
        }
        assert!(run_png_decode_case(&[]).is_none());
        assert!(run_png_decode_case(&[0]).is_none());
        assert!(run_png_decode_case(&vec![0; MAX_INPUT_BYTES + 2]).is_none());
    }

    #[test]
    fn stored_framing_turns_raw_scanlines_into_a_decodable_png() {
        // Three rows of 20 samples with filters Sub, Up, and Paeth.
        let mut rows = Vec::new();
        for filter in [1_u8, 2, 4] {
            rows.push(filter);
            rows.extend((0..20_u8).map(|x| x * 11 + filter));
        }
        let png = raw_gray_png(20, 3, 0, &rows);
        assert_eq!(
            run_png_decode_case(&framed(2, &png)).unwrap(),
            Ok(PngOracle::Matched)
        );
        // Without the repair the same bytes stop at the first checksum.
        assert_eq!(
            run_png_decode_case(&framed(0, &png)).unwrap(),
            Err(PngError::Malformed("PNG chunk CRC mismatch"))
        );
        // A repaired CRC alone leaves raw scanlines where zlib data belongs.
        assert!(run_png_decode_case(&framed(1, &png)).unwrap().is_err());

        // Adam7 passes of a 3x3 image: 1, 1 (pass 4), 2 (5), 2x1 (6), and 3.
        let adam7 = [0, 9, 1, 8, 1, 7, 6, 2, 5, 2, 4, 4, 3, 2, 1];
        let png = raw_gray_png(3, 3, 1, &adam7);
        assert_eq!(
            run_png_decode_case(&framed(2, &png)).unwrap(),
            Ok(PngOracle::Matched)
        );
    }

    #[test]
    fn engine_lane_writes_every_output_and_keeps_requested_metadata() {
        for output in 0..4_u8 {
            for policy in 0..4_u8 {
                let bytes = framed(output << 2 | policy << 4 | 0x40, ICC_EXIF);
                fuzz_transcode_png(&bytes);
                let (request, result) = run_png_case(&bytes).unwrap();
                let result = result.unwrap_or_else(|error| {
                    panic!("output {output}, policy {policy}: {error}");
                });
                assert_eq!(result.format, request.output_format);
                // This file has no rights fields, so only `KeepSafe` keeps any.
                let preserved = result.report.preserved_metadata;
                assert_eq!(preserved.is_empty(), policy < 2, "policy {policy}");
            }
        }
    }

    #[test]
    fn engine_lane_refuses_alpha_for_baseline_jpeg_only() {
        for (output, refused) in [(0, false), (1, true), (2, false), (3, false)] {
            let bytes = framed(output << 2 | 0x80, TRNS_PALETTE);
            fuzz_transcode_png(&bytes);
            let (_, result) = run_png_case(&bytes).unwrap();
            assert_eq!(result.is_err(), refused, "output {output}: {result:?}");
            if let Err(error) = result {
                assert_eq!(error.kind(), ProcessingErrorKind::UnsupportedInput);
            }
        }
    }
}
