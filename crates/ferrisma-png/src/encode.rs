//! Streaming `O(width)` PNG (ISO/IEC 15948:2025) encoder backed by `fdeflate`
//! (`Fastest`) and `flate2`/`zlib-rs` (levels `0..=9`), with incremental
//! `max_output_bytes` enforcement.

use std::io::{self, Write};

use flate2::{Compress, Compression, FlushCompress, Status};

use crate::chunk::{ColorType, MAX_PNG_U32, PNG_SIGNATURE, PngClli, PngMdcv, chunk_crc};
use crate::error::Error;
use crate::filter::{filter_row_adaptive, filter_row_fixed};

/// Maximum payload size of one emitted `IDAT` chunk (32 KiB).
const IDAT_CHUNK_SIZE: usize = 32 * 1024;
/// Byte length of the final `IEND` chunk (4 length + 4 type + 4 CRC).
const IEND_CHUNK_BYTES: usize = 12;

/// Compression preset or explicit zlib level for PNG output.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PngCompression {
    /// Ultra-fast single-block PNG-tuned Huffman + zero-RLE (`fdeflate`).
    Fastest,
    /// Fast DEFLATE (`zlib-rs` level 1).
    Fast,
    /// Balanced speed and file size (`zlib-rs` level 6, default).
    #[default]
    Balanced,
    /// Maximum standard DEFLATE compression (`zlib-rs` level 9).
    Best,
    /// Explicit DEFLATE compression level (`0..=9` via `zlib-rs`).
    Level(u8),
}

/// Scanline filter strategy for PNG output.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PngFilter {
    /// Per-row minimum sum-of-absolute-differences heuristic across all 5 filters (default).
    #[default]
    Adaptive,
    /// Filter 0 (None).
    None,
    /// Filter 1 (Sub).
    Sub,
    /// Filter 2 (Up).
    Up,
    /// Filter 3 (Average).
    Average,
    /// Filter 4 (Paeth).
    Paeth,
}

/// Output color chunks written before the first `IDAT` chunk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorSignal {
    /// Write `sRGB` with rendering intent 1 (Relative Colorimetric, ADR-0016).
    Srgb,
    /// Write PNG 3rd Edition `cICP`, plus optional `cLLI` and `mDCV` chunks.
    Cicp {
        cicp: [u8; 4],
        clli: Option<PngClli>,
        mdcv: Option<PngMdcv>,
    },
}

/// Configuration for [`StreamingEncoder`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EncoderConfig {
    pub width: u32,
    pub height: u32,
    pub color_type: ColorType,
    pub bit_depth: u8,
    pub compression: PngCompression,
    pub filter: PngFilter,
    pub color: ColorSignal,
    pub max_output_bytes: usize,
}

/// Buffered writer that wraps compressed deflate output into 32 KiB `IDAT`
/// chunks while enforcing `max_output_bytes` incrementally.
struct BoundedIdatSink {
    out: Vec<u8>,
    idat_buf: Vec<u8>,
    max_output_bytes: usize,
    limit_error: Option<Error>,
}

impl BoundedIdatSink {
    fn new(max_output_bytes: usize) -> Self {
        Self {
            out: Vec::new(),
            idat_buf: Vec::with_capacity(IDAT_CHUNK_SIZE),
            max_output_bytes,
            limit_error: None,
        }
    }

    fn write_raw_bytes(&mut self, data: &[u8]) -> Result<(), Error> {
        let needed = self
            .out
            .len()
            .checked_add(data.len())
            .ok_or(Error::OutputLimit {
                needed: usize::MAX,
                limit: self.max_output_bytes,
            })?;
        if needed > self.max_output_bytes {
            return Err(Error::OutputLimit {
                needed,
                limit: self.max_output_bytes,
            });
        }
        if self.out.try_reserve(data.len()).is_err() {
            return Err(Error::Allocation);
        }
        self.out.extend_from_slice(data);
        Ok(())
    }

    fn write_chunk(&mut self, kind: [u8; 4], payload: &[u8]) -> Result<(), Error> {
        let len_u32 =
            u32::try_from(payload.len()).map_err(|_| Error::InvalidOptions("chunk too large"))?;
        let chunk_bytes = 12_usize
            .checked_add(payload.len())
            .ok_or(Error::OutputLimit {
                needed: usize::MAX,
                limit: self.max_output_bytes,
            })?;
        let needed = self
            .out
            .len()
            .checked_add(chunk_bytes)
            .ok_or(Error::OutputLimit {
                needed: usize::MAX,
                limit: self.max_output_bytes,
            })?;
        if needed > self.max_output_bytes {
            return Err(Error::OutputLimit {
                needed,
                limit: self.max_output_bytes,
            });
        }
        if self.out.try_reserve(chunk_bytes).is_err() {
            return Err(Error::Allocation);
        }
        let type_start = self.out.len() + 4;
        self.out.extend_from_slice(&len_u32.to_be_bytes());
        self.out.extend_from_slice(&kind);
        self.out.extend_from_slice(payload);
        let crc = chunk_crc(&self.out[type_start..]);
        self.out.extend_from_slice(&crc.to_be_bytes());
        Ok(())
    }

    fn flush_idat(&mut self) -> Result<(), Error> {
        if self.idat_buf.is_empty() {
            return Ok(());
        }
        // Account for the mandatory trailing IEND chunk too so we fail early.
        let chunk_bytes = 12_usize + self.idat_buf.len();
        let projected = self
            .out
            .len()
            .saturating_add(chunk_bytes)
            .saturating_add(IEND_CHUNK_BYTES);
        if projected > self.max_output_bytes {
            let err = Error::OutputLimit {
                needed: projected,
                limit: self.max_output_bytes,
            };
            self.limit_error = Some(err.clone());
            return Err(err);
        }
        let payload = core::mem::take(&mut self.idat_buf);
        let res = self.write_chunk(*b"IDAT", &payload);
        self.idat_buf = payload;
        self.idat_buf.clear();
        if let Err(err) = res {
            self.limit_error = Some(err.clone());
            return Err(err);
        }
        Ok(())
    }

    fn push_compressed(&mut self, mut data: &[u8]) -> Result<(), Error> {
        while !data.is_empty() {
            let space = IDAT_CHUNK_SIZE - self.idat_buf.len();
            let take = space.min(data.len());
            self.idat_buf.extend_from_slice(&data[..take]);
            data = &data[take..];
            if self.idat_buf.len() == IDAT_CHUNK_SIZE {
                self.flush_idat()?;
            }
        }
        Ok(())
    }

    fn finish(mut self) -> Result<Vec<u8>, Error> {
        if let Some(err) = self.limit_error {
            return Err(err);
        }
        self.flush_idat()?;
        self.write_chunk(*b"IEND", &[])?;
        Ok(self.out)
    }
}

impl Write for BoundedIdatSink {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.push_compressed(buf)
            .map_err(|err| io::Error::other(err.to_string()))?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.flush_idat()
            .map_err(|err| io::Error::other(err.to_string()))
    }
}

enum CompressorBackend {
    Fdeflate(Box<fdeflate::Compressor<BoundedIdatSink>>),
    Zlib {
        compress: Box<Compress>,
        sink: BoundedIdatSink,
        scratch: Vec<u8>,
    },
}

impl CompressorBackend {
    fn write_filtered_row(&mut self, row: &[u8]) -> Result<(), Error> {
        match self {
            Self::Fdeflate(comp) => {
                if let Err(io_err) = comp.write_data(row) {
                    return Err(Error::Malformed(if io_err.kind() == io::ErrorKind::Other {
                        // Surface output-limit errors cleanly on finish or map via sink;
                        // fdeflate consumes writer on finish, so check error message.
                        return Err(Error::OutputLimit {
                            needed: 0,
                            limit: 0,
                        });
                    } else {
                        "fdeflate compression failed"
                    }));
                }
                Ok(())
            }
            Self::Zlib {
                compress,
                sink,
                scratch,
            } => {
                let mut offset = 0;
                while offset < row.len() {
                    let before_in = compress.total_in();
                    let before_out = compress.total_out();
                    let status = compress
                        .compress(&row[offset..], scratch, FlushCompress::None)
                        .map_err(|_| Error::Malformed("zlib compression failed"))?;
                    #[allow(clippy::cast_possible_truncation)]
                    let consumed = (compress.total_in() - before_in) as usize;
                    #[allow(clippy::cast_possible_truncation)]
                    let produced = (compress.total_out() - before_out) as usize;
                    offset += consumed;
                    if produced > 0 {
                        sink.push_compressed(&scratch[..produced])?;
                    }
                    if status == Status::StreamEnd || (consumed == 0 && produced == 0) {
                        break;
                    }
                }
                Ok(())
            }
        }
    }

    fn finish(self, max_output_bytes: usize) -> Result<Vec<u8>, Error> {
        match self {
            Self::Fdeflate(comp) => {
                let sink = comp.finish().map_err(|io_err| {
                    if io_err.kind() == io::ErrorKind::Other
                        && io_err.to_string().contains("output needs")
                    {
                        Error::OutputLimit {
                            needed: max_output_bytes.saturating_add(1),
                            limit: max_output_bytes,
                        }
                    } else {
                        Error::Malformed("fdeflate finish failed")
                    }
                })?;
                sink.finish()
            }
            Self::Zlib {
                mut compress,
                mut sink,
                mut scratch,
            } => {
                loop {
                    let before_out = compress.total_out();
                    let status = compress
                        .compress(&[], &mut scratch, FlushCompress::Finish)
                        .map_err(|_| Error::Malformed("zlib finish failed"))?;
                    #[allow(clippy::cast_possible_truncation)]
                    let produced = (compress.total_out() - before_out) as usize;
                    if produced > 0 {
                        sink.push_compressed(&scratch[..produced])?;
                    }
                    match status {
                        Status::StreamEnd => break,
                        Status::Ok | Status::BufError => {
                            if produced == 0 {
                                return Err(Error::Malformed("zlib finish stalled"));
                            }
                        }
                    }
                }
                sink.finish()
            }
        }
    }
}

/// Streaming row-by-row PNG encoder (`O(width)` working memory).
pub struct StreamingEncoder {
    width: usize,
    height: u32,
    rows_written: u32,
    channels: usize,
    bit_depth: u8,
    bpp: usize,
    filter: PngFilter,
    max_output_bytes: usize,
    prev_row: Vec<u8>,
    cur_row: Vec<u8>,
    filtered_row: Vec<u8>,
    filter_scratch: Vec<u8>,
    backend: Option<CompressorBackend>,
}

impl StreamingEncoder {
    /// Create a new streaming PNG encoder and emit the signature, `IHDR`, and
    /// color metadata chunks immediately.
    ///
    /// # Errors
    /// Returns [`Error::InvalidOptions`] for unsupported dimensions/depth/level
    /// or [`Error::OutputLimit`] if the header alone exceeds `max_output_bytes`.
    pub fn new(config: EncoderConfig) -> Result<Self, Error> {
        Self::new_with_metadata(config, None, None)
    }

    /// Create a new streaming PNG encoder and emit the signature, `IHDR`,
    /// color chunks, and optional sanitized `eXIf` (raw TIFF) and `iTXt`
    /// (`XML:com.adobe.xmp`) chunks immediately before `IDAT` (ADR-0052).
    ///
    /// # Errors
    /// Returns [`Error::InvalidOptions`] for unsupported dimensions/depth/level
    /// or oversized metadata chunks, or [`Error::OutputLimit`] if the header
    /// and metadata chunks exceed `max_output_bytes`.
    #[allow(clippy::too_many_lines)]
    pub fn new_with_metadata(
        config: EncoderConfig,
        exif: Option<&[u8]>,
        xmp: Option<&[u8]>,
    ) -> Result<Self, Error> {
        if config.width == 0
            || config.height == 0
            || config.width > MAX_PNG_U32
            || config.height > MAX_PNG_U32
        {
            return Err(Error::InvalidOptions("invalid PNG output dimensions"));
        }
        if config.max_output_bytes == 0 {
            return Err(Error::InvalidOptions("max_output_bytes must be nonzero"));
        }
        if !matches!(config.bit_depth, 8 | 16) {
            return Err(Error::InvalidOptions(
                "PNG output bit depth must be 8 or 16",
            ));
        }
        if config.color_type == ColorType::Indexed {
            return Err(Error::InvalidOptions(
                "indexed PNG encoding is not supported",
            ));
        }
        if let PngCompression::Level(level) = config.compression
            && level > 9
        {
            return Err(Error::InvalidOptions(
                "PNG compression level must be in 0..=9",
            ));
        }

        let width =
            usize::try_from(config.width).map_err(|_| Error::InvalidOptions("width overflow"))?;
        let channels = config.color_type.raw_samples_per_pixel();
        let bytes_per_sample = usize::from(config.bit_depth / 8);
        let bpp = channels * bytes_per_sample;
        let raw_row_bytes = width
            .checked_mul(bpp)
            .ok_or(Error::InvalidOptions("scanline byte count overflow"))?;

        let mut sink = BoundedIdatSink::new(config.max_output_bytes);
        sink.write_raw_bytes(&PNG_SIGNATURE)?;

        // IHDR (13 bytes).
        let mut ihdr = [0_u8; 13];
        ihdr[0..4].copy_from_slice(&config.width.to_be_bytes());
        ihdr[4..8].copy_from_slice(&config.height.to_be_bytes());
        ihdr[8] = config.bit_depth;
        ihdr[9] = config.color_type as u8;
        ihdr[10] = 0; // deflate
        ihdr[11] = 0; // adaptive filter method 0
        ihdr[12] = 0; // non-interlaced
        sink.write_chunk(*b"IHDR", &ihdr)?;

        // Color chunks (before IDAT).
        match config.color {
            ColorSignal::Srgb => {
                // Rendering intent 1 = Relative Colorimetric (ADR-0016).
                sink.write_chunk(*b"sRGB", &[1])?;
            }
            ColorSignal::Cicp { cicp, clli, mdcv } => {
                sink.write_chunk(*b"cICP", &cicp)?;
                if let Some(clli) = clli {
                    let mut payload = [0_u8; 8];
                    payload[0..4].copy_from_slice(&clli.max_cll_0001.to_be_bytes());
                    payload[4..8].copy_from_slice(&clli.max_fall_0001.to_be_bytes());
                    sink.write_chunk(*b"cLLI", &payload)?;
                }
                if let Some(PngMdcv(raw)) = mdcv {
                    sink.write_chunk(*b"mDCV", &raw)?;
                }
            }
        }

        // Optional sanitized metadata chunks before IDAT (ADR-0052).
        if let Some(exif_bytes) = exif
            && !exif_bytes.is_empty()
        {
            if exif_bytes.len() > MAX_PNG_U32 as usize {
                return Err(Error::InvalidOptions("PNG eXIf chunk exceeds 2^31-1 bytes"));
            }
            sink.write_chunk(*b"eXIf", exif_bytes)?;
        }
        if let Some(xmp_bytes) = xmp
            && !xmp_bytes.is_empty()
        {
            const XMP_ITXT_PREFIX: &[u8] = b"XML:com.adobe.xmp\0\0\0\0\0";
            let payload_len = XMP_ITXT_PREFIX
                .len()
                .checked_add(xmp_bytes.len())
                .ok_or(Error::InvalidOptions("PNG iTXt chunk size overflow"))?;
            if payload_len > MAX_PNG_U32 as usize {
                return Err(Error::InvalidOptions("PNG iTXt chunk exceeds 2^31-1 bytes"));
            }
            let mut itxt = Vec::new();
            if itxt.try_reserve_exact(payload_len).is_err() {
                return Err(Error::Allocation);
            }
            itxt.extend_from_slice(XMP_ITXT_PREFIX);
            itxt.extend_from_slice(xmp_bytes);
            sink.write_chunk(*b"iTXt", &itxt)?;
        }

        let filtered_len = raw_row_bytes
            .checked_add(1)
            .ok_or(Error::InvalidOptions("PNG scanline length overflow"))?;
        let needs_scratch = config.filter == PngFilter::Adaptive;
        let try_alloc_zeroed = |len: usize| -> Result<Vec<u8>, Error> {
            let mut buf = Vec::new();
            if buf.try_reserve_exact(len).is_err() {
                return Err(Error::Allocation);
            }
            buf.resize(len, 0);
            Ok(buf)
        };
        let prev_row = try_alloc_zeroed(raw_row_bytes)?;
        let cur_row = try_alloc_zeroed(raw_row_bytes)?;
        let filtered_row = try_alloc_zeroed(filtered_len)?;
        let filter_scratch = if needs_scratch {
            try_alloc_zeroed(filtered_len)?
        } else {
            Vec::new()
        };

        let backend = match config.compression {
            PngCompression::Fastest => {
                let comp = fdeflate::Compressor::new(sink).map_err(|_| Error::OutputLimit {
                    needed: config.max_output_bytes.saturating_add(1),
                    limit: config.max_output_bytes,
                })?;
                CompressorBackend::Fdeflate(Box::new(comp))
            }
            other => {
                let level = match other {
                    PngCompression::Fast => 1,
                    PngCompression::Balanced => 6,
                    PngCompression::Best => 9,
                    PngCompression::Level(n) => u32::from(n),
                    PngCompression::Fastest => unreachable!(),
                };
                CompressorBackend::Zlib {
                    compress: Box::new(Compress::new(Compression::new(level), true)),
                    sink,
                    scratch: try_alloc_zeroed(IDAT_CHUNK_SIZE)?,
                }
            }
        };

        Ok(Self {
            width,
            height: config.height,
            rows_written: 0,
            channels,
            bit_depth: config.bit_depth,
            bpp,
            filter: config.filter,
            max_output_bytes: config.max_output_bytes,
            prev_row,
            cur_row,
            filtered_row,
            filter_scratch,
            backend: Some(backend),
        })
    }

    /// Write one 8-bit scanline matching the configured channel count.
    ///
    /// # Errors
    /// Returns [`Error::InvalidOptions`] on wrong row length/depth/count or
    /// [`Error::OutputLimit`] when `max_output_bytes` is exceeded.
    pub fn write_row_u8(&mut self, row: &[u8]) -> Result<(), Error> {
        if self.bit_depth != 8 || row.len() != self.cur_row.len() {
            return Err(Error::InvalidOptions("row length or bit depth mismatch"));
        }
        self.cur_row.copy_from_slice(row);
        self.encode_current_row()
    }

    /// Write one 8-bit RGB scanline directly from 4-channel RGBA input (dropping
    /// the constant opaque alpha lane without an intermediate frame copy).
    ///
    /// # Errors
    /// Returns [`Error::InvalidOptions`] on wrong row length/layout or
    /// [`Error::OutputLimit`] when `max_output_bytes` is exceeded.
    pub fn write_row_rgb_from_rgba_u8(&mut self, rgba: &[u8]) -> Result<(), Error> {
        if self.bit_depth != 8 || self.channels != 3 || rgba.len() != self.width * 4 {
            return Err(Error::InvalidOptions(
                "RGBA->RGB row length or layout mismatch",
            ));
        }
        for (dst, src) in self
            .cur_row
            .as_chunks_mut::<3>()
            .0
            .iter_mut()
            .zip(rgba.as_chunks::<4>().0.iter())
        {
            dst[0] = src[0];
            dst[1] = src[1];
            dst[2] = src[2];
        }
        self.encode_current_row()
    }

    /// Write one 8-bit Grayscale scanline directly from 4-channel achromatic
    /// RGBA input (taking the red/luma channel without an intermediate frame copy).
    ///
    /// # Errors
    /// Returns [`Error::InvalidOptions`] on wrong row length/layout or
    /// [`Error::OutputLimit`] when `max_output_bytes` is exceeded.
    pub fn write_row_gray_from_rgba_u8(&mut self, rgba: &[u8]) -> Result<(), Error> {
        if self.bit_depth != 8 || self.channels != 1 || rgba.len() != self.width * 4 {
            return Err(Error::InvalidOptions(
                "RGBA->Gray row length or layout mismatch",
            ));
        }
        for (dst, src) in self.cur_row.iter_mut().zip(rgba.as_chunks::<4>().0.iter()) {
            *dst = src[0];
        }
        self.encode_current_row()
    }

    /// Write one 16-bit native-endian scanline matching the configured channel count.
    ///
    /// # Errors
    /// Returns [`Error::InvalidOptions`] on wrong row length/depth/count or
    /// [`Error::OutputLimit`] when `max_output_bytes` is exceeded.
    pub fn write_row_u16(&mut self, row: &[u16]) -> Result<(), Error> {
        if self.bit_depth != 16 || row.len() != self.width * self.channels {
            return Err(Error::InvalidOptions("16-bit row length or depth mismatch"));
        }
        for (dst, &sample) in self
            .cur_row
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip(row.iter())
        {
            *dst = sample.to_be_bytes();
        }
        self.encode_current_row()
    }

    /// Write one 16-bit RGB scanline directly from 4-channel native-endian RGBA16
    /// input (dropping the opaque alpha lane on the fly).
    ///
    /// # Errors
    /// Returns [`Error::InvalidOptions`] on wrong row length/layout or
    /// [`Error::OutputLimit`] when `max_output_bytes` is exceeded.
    pub fn write_row_rgb_from_rgba_u16(&mut self, rgba: &[u16]) -> Result<(), Error> {
        if self.bit_depth != 16 || self.channels != 3 || rgba.len() != self.width * 4 {
            return Err(Error::InvalidOptions(
                "RGBA16->RGB16 row length or layout mismatch",
            ));
        }
        for (dst, src) in self
            .cur_row
            .as_chunks_mut::<6>()
            .0
            .iter_mut()
            .zip(rgba.as_chunks::<4>().0.iter())
        {
            let r = src[0].to_be_bytes();
            let g = src[1].to_be_bytes();
            let b = src[2].to_be_bytes();
            dst[0] = r[0];
            dst[1] = r[1];
            dst[2] = g[0];
            dst[3] = g[1];
            dst[4] = b[0];
            dst[5] = b[1];
        }
        self.encode_current_row()
    }

    /// Write one 16-bit Grayscale scanline directly from 4-channel native-endian
    /// achromatic RGBA16 input (taking the red/luma channel on the fly).
    ///
    /// # Errors
    /// Returns [`Error::InvalidOptions`] on wrong row length/layout or
    /// [`Error::OutputLimit`] when `max_output_bytes` is exceeded.
    pub fn write_row_gray_from_rgba_u16(&mut self, rgba: &[u16]) -> Result<(), Error> {
        if self.bit_depth != 16 || self.channels != 1 || rgba.len() != self.width * 4 {
            return Err(Error::InvalidOptions(
                "RGBA16->Gray16 row length or layout mismatch",
            ));
        }
        for (dst, src) in self
            .cur_row
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip(rgba.as_chunks::<4>().0.iter())
        {
            *dst = src[0].to_be_bytes();
        }
        self.encode_current_row()
    }

    fn encode_current_row(&mut self) -> Result<(), Error> {
        if self.rows_written >= self.height {
            return Err(Error::InvalidOptions(
                "too many rows written to PNG encoder",
            ));
        }
        match self.filter {
            PngFilter::Adaptive => filter_row_adaptive(
                self.bpp,
                &self.prev_row,
                &self.cur_row,
                &mut self.filtered_row,
                &mut self.filter_scratch,
            ),
            PngFilter::None => {
                filter_row_fixed(
                    0,
                    self.bpp,
                    &self.prev_row,
                    &self.cur_row,
                    &mut self.filtered_row,
                );
            }
            PngFilter::Sub => {
                filter_row_fixed(
                    1,
                    self.bpp,
                    &self.prev_row,
                    &self.cur_row,
                    &mut self.filtered_row,
                );
            }
            PngFilter::Up => {
                filter_row_fixed(
                    2,
                    self.bpp,
                    &self.prev_row,
                    &self.cur_row,
                    &mut self.filtered_row,
                );
            }
            PngFilter::Average => {
                filter_row_fixed(
                    3,
                    self.bpp,
                    &self.prev_row,
                    &self.cur_row,
                    &mut self.filtered_row,
                );
            }
            PngFilter::Paeth => {
                filter_row_fixed(
                    4,
                    self.bpp,
                    &self.prev_row,
                    &self.cur_row,
                    &mut self.filtered_row,
                );
            }
        }
        let backend = self
            .backend
            .as_mut()
            .ok_or(Error::InvalidOptions("PNG encoder already finished"))?;
        match backend.write_filtered_row(&self.filtered_row) {
            Ok(()) => {}
            Err(Error::OutputLimit {
                needed: 0,
                limit: 0,
            }) => {
                return Err(Error::OutputLimit {
                    needed: self.max_output_bytes.saturating_add(1),
                    limit: self.max_output_bytes,
                });
            }
            Err(err) => return Err(err),
        }
        core::mem::swap(&mut self.prev_row, &mut self.cur_row);
        self.rows_written += 1;
        Ok(())
    }

    /// Finish the DEFLATE stream, flush the final `IDAT` chunk, write `IEND`,
    /// and return the complete PNG bytes.
    ///
    /// # Errors
    /// Returns [`Error::InvalidOptions`] if fewer than `height` rows were
    /// written, or [`Error::OutputLimit`] if the final bytes exceed
    /// `max_output_bytes`.
    pub fn finish(mut self) -> Result<Vec<u8>, Error> {
        if self.rows_written != self.height {
            return Err(Error::InvalidOptions(
                "PNG encoder finished before all rows were written",
            ));
        }
        let backend = self
            .backend
            .take()
            .ok_or(Error::InvalidOptions("PNG encoder already finished"))?;
        let bytes = backend.finish(self.max_output_bytes)?;
        if bytes.len() > self.max_output_bytes {
            return Err(Error::OutputLimit {
                needed: bytes.len(),
                limit: self.max_output_bytes,
            });
        }
        Ok(bytes)
    }
}
