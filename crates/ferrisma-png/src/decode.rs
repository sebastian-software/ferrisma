//! Streaming non-interlaced and Adam7 PNG row decoders, plus bounded zlib
//! decompression for metadata chunks (`iCCP`, compressed XMP `iTXt`).

use core::ops::Range;

use flate2::{Decompress, FlushDecompress, Status};

use crate::chunk::{ColorType, InterlaceMethod, PngMetadata, Trns, chunk_crc};
use crate::error::{DecodeError, Error};
use crate::filter::unfilter_row;

/// Decoded pixel format produced for a PNG image.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OutputFormat {
    Gray8,
    GrayAlpha8,
    Rgb8,
    Rgba8,
    Gray16,
    GrayAlpha16,
    Rgb16,
    Rgba16,
}

impl OutputFormat {
    /// Determine the decoded pixel format for `meta`.
    #[must_use]
    pub fn from_metadata(meta: &PngMetadata<'_>) -> Self {
        let deep = meta.ihdr.bit_depth == 16;
        let has_trns = meta.trns.is_some();
        match (meta.ihdr.color_type, deep, has_trns) {
            (ColorType::Grayscale, false, false) => Self::Gray8,
            (ColorType::Grayscale, false, true) | (ColorType::GrayscaleAlpha, false, _) => {
                Self::GrayAlpha8
            }
            (ColorType::Grayscale, true, false) => Self::Gray16,
            (ColorType::Grayscale, true, true) | (ColorType::GrayscaleAlpha, true, _) => {
                Self::GrayAlpha16
            }
            (ColorType::Truecolor | ColorType::Indexed, false, false) => Self::Rgb8,
            (ColorType::Truecolor | ColorType::Indexed, false, true)
            | (ColorType::TruecolorAlpha, false, _) => Self::Rgba8,
            (ColorType::Truecolor, true, false) => Self::Rgb16,
            (ColorType::Truecolor, true, true) | (ColorType::TruecolorAlpha, true, _) => {
                Self::Rgba16
            }
            (ColorType::Indexed, true, _) => unreachable!("indexed PNG cannot be 16-bit"),
        }
    }

    /// Channels per decoded pixel (`1..=4`).
    #[must_use]
    pub const fn channels(self) -> usize {
        match self {
            Self::Gray8 | Self::Gray16 => 1,
            Self::GrayAlpha8 | Self::GrayAlpha16 => 2,
            Self::Rgb8 | Self::Rgb16 => 3,
            Self::Rgba8 | Self::Rgba16 => 4,
        }
    }

    /// True when the decoded output is 16-bit native-endian `u16` samples.
    #[must_use]
    pub const fn is_16bit(self) -> bool {
        matches!(
            self,
            Self::Gray16 | Self::GrayAlpha16 | Self::Rgb16 | Self::Rgba16
        )
    }

    /// True when the decoded output is grayscale (`Gray` or `GrayAlpha`).
    #[must_use]
    pub const fn is_gray(self) -> bool {
        matches!(
            self,
            Self::Gray8 | Self::GrayAlpha8 | Self::Gray16 | Self::GrayAlpha16
        )
    }

    /// True when the decoded output carries an alpha channel.
    #[must_use]
    pub const fn has_alpha(self) -> bool {
        matches!(
            self,
            Self::GrayAlpha8 | Self::Rgba8 | Self::GrayAlpha16 | Self::Rgba16
        )
    }
}

/// Borrowed decoded scanline handed to the caller's row sink.
#[derive(Clone, Copy, Debug)]
pub enum DecodedRow<'a> {
    U8(&'a [u8]),
    U16(&'a [u16]),
}

/// Error returned by [`inflate_bounded_with`].
#[derive(Debug)]
pub enum InflateSinkError<E> {
    /// Zlib decompression or bound error.
    Decode(Error),
    /// Caller sink error (for example, engine `MemoryBudget` exhaustion).
    Sink(E),
}

/// Stream-decompress a zlib payload through an 8 KiB stack buffer into
/// `on_chunk`, enforcing `max_bytes` without allocating an intermediate `Vec`.
///
/// # Errors
/// Returns [`InflateSinkError::Decode`] with [`Error::ProfileTooLarge`] if
/// decompressed bytes exceed `max_bytes` or [`Error::Malformed`] if the zlib
/// stream is corrupt or truncated, or [`InflateSinkError::Sink`] if `on_chunk`
/// returns an error.
pub fn inflate_bounded_with<E>(
    compressed: &[u8],
    max_bytes: usize,
    mut on_chunk: impl FnMut(&[u8]) -> Result<(), E>,
) -> Result<(), InflateSinkError<E>> {
    let mut decomp = Decompress::new(true);
    let mut chunk_buf = [0_u8; 8192];
    let mut in_pos = 0_usize;
    let mut total_emitted = 0_usize;

    loop {
        let before_in = decomp.total_in();
        let before_out = decomp.total_out();
        let status = decomp
            .decompress(&compressed[in_pos..], &mut chunk_buf, FlushDecompress::None)
            .map_err(|_| {
                InflateSinkError::Decode(Error::Malformed("corrupt zlib stream in metadata chunk"))
            })?;
        #[allow(clippy::cast_possible_truncation)]
        let consumed = (decomp.total_in() - before_in) as usize;
        #[allow(clippy::cast_possible_truncation)]
        let produced = (decomp.total_out() - before_out) as usize;
        in_pos += consumed;

        if produced > 0 {
            let new_len = total_emitted
                .checked_add(produced)
                .ok_or(InflateSinkError::Decode(Error::ProfileTooLarge))?;
            if new_len > max_bytes {
                return Err(InflateSinkError::Decode(Error::ProfileTooLarge));
            }
            on_chunk(&chunk_buf[..produced]).map_err(InflateSinkError::Sink)?;
            total_emitted = new_len;
        }

        match status {
            Status::StreamEnd => return Ok(()),
            Status::BufError => {
                if consumed == 0 && produced == 0 {
                    return Err(InflateSinkError::Decode(Error::Malformed(
                        "truncated zlib stream in metadata chunk",
                    )));
                }
            }
            Status::Ok => {
                if consumed == 0 && produced == 0 {
                    return Err(InflateSinkError::Decode(Error::Malformed(
                        "stalled or truncated zlib stream in metadata chunk",
                    )));
                }
            }
        }
    }
}

/// Decompress a zlib stream with a strict upper bound on output bytes so zip
/// bombs fail immediately without allocating `max_bytes` up front.
///
/// # Errors
/// Returns [`Error::ProfileTooLarge`] if decompressed bytes exceed `max_bytes`,
/// [`Error::Malformed`] if the zlib stream is corrupt or truncated, or
/// [`Error::Allocation`] on allocation failure.
pub fn inflate_bounded(compressed: &[u8], max_bytes: usize) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    match inflate_bounded_with(compressed, max_bytes, |chunk| {
        if out.try_reserve(chunk.len()).is_err() {
            return Err(Error::Allocation);
        }
        out.extend_from_slice(chunk);
        Ok(())
    }) {
        Ok(()) => Ok(out),
        Err(InflateSinkError::Decode(err) | InflateSinkError::Sink(err)) => Err(err),
    }
}

/// Staging buffer size for streaming zlib inflate (64 KiB).
const INFLATE_BUF_SIZE: usize = 64 * 1024;

/// Streaming IDAT reader over verified contiguous `IDAT` chunks with a 64 KiB
/// output staging buffer to amortize `zlib-rs` inflate calls across scanlines.
struct IdatStream<'a> {
    bytes: &'a [u8],
    chunks: &'a [Range<usize>],
    chunk_index: usize,
    chunk_offset: usize,
    decomp: Decompress,
    finished: bool,
    buf: Vec<u8>,
    buf_pos: usize,
    buf_len: usize,
}

impl<'a> IdatStream<'a> {
    fn new(bytes: &'a [u8], chunks: &'a [Range<usize>]) -> Self {
        Self {
            bytes,
            chunks,
            chunk_index: 0,
            chunk_offset: 0,
            decomp: Decompress::new(true),
            finished: false,
            buf: vec![0_u8; INFLATE_BUF_SIZE],
            buf_pos: 0,
            buf_len: 0,
        }
    }

    /// Ensure the current `IDAT` chunk has its CRC-32 verified and return the
    /// remaining unread payload slice of the current chunk.
    fn current_input(&mut self) -> Result<&'a [u8], Error> {
        while self.chunk_index < self.chunks.len() {
            let range = &self.chunks[self.chunk_index];
            if self.chunk_offset == 0 {
                // Verify chunk CRC-32 before feeding any payload byte to inflate.
                let expected = u32::from_be_bytes([
                    self.bytes[range.end],
                    self.bytes[range.end + 1],
                    self.bytes[range.end + 2],
                    self.bytes[range.end + 3],
                ]);
                let actual = chunk_crc(&self.bytes[range.start..range.end]);
                if actual != expected {
                    return Err(Error::Malformed("IDAT chunk CRC mismatch"));
                }
            }
            let payload = &self.bytes[range.start + 4..range.end];
            if self.chunk_offset < payload.len() {
                return Ok(&payload[self.chunk_offset..]);
            }
            self.chunk_index += 1;
            self.chunk_offset = 0;
        }
        Ok(&[])
    }

    /// Refill the internal 64 KiB staging buffer from the zlib stream.
    fn refill(&mut self) -> Result<(), Error> {
        self.buf_pos = 0;
        self.buf_len = 0;
        while self.buf_len == 0 {
            if self.finished {
                return Err(Error::Malformed("IDAT zlib stream ended before all rows"));
            }
            let input = self.current_input()?;
            let before_in = self.decomp.total_in();
            let before_out = self.decomp.total_out();
            let status = self
                .decomp
                .decompress(input, &mut self.buf, FlushDecompress::None)
                .map_err(|_| Error::Malformed("corrupt IDAT zlib stream"))?;
            #[allow(clippy::cast_possible_truncation)]
            let consumed = (self.decomp.total_in() - before_in) as usize;
            #[allow(clippy::cast_possible_truncation)]
            let produced = (self.decomp.total_out() - before_out) as usize;
            self.chunk_offset += consumed;
            self.buf_len = produced;

            match status {
                Status::StreamEnd => {
                    self.finished = true;
                    if self.buf_len == 0 {
                        return Err(Error::Malformed(
                            "IDAT zlib stream ended with missing scanline bytes",
                        ));
                    }
                }
                Status::Ok | Status::BufError => {
                    if consumed == 0 && produced == 0 {
                        return Err(Error::Malformed("truncated IDAT zlib stream"));
                    }
                }
            }
        }
        Ok(())
    }

    /// Fill `dst` completely with decompressed bytes from the `IDAT` zlib stream.
    fn read_exact(&mut self, mut dst: &mut [u8]) -> Result<(), Error> {
        while !dst.is_empty() {
            let avail = self.buf_len - self.buf_pos;
            if avail > 0 {
                let take = avail.min(dst.len());
                dst[..take].copy_from_slice(&self.buf[self.buf_pos..self.buf_pos + take]);
                self.buf_pos += take;
                dst = &mut dst[take..];
            } else if dst.len() >= INFLATE_BUF_SIZE {
                if self.finished {
                    return Err(Error::Malformed("IDAT zlib stream ended before all rows"));
                }
                let input = self.current_input()?;
                let before_in = self.decomp.total_in();
                let before_out = self.decomp.total_out();
                let status = self
                    .decomp
                    .decompress(input, dst, FlushDecompress::None)
                    .map_err(|_| Error::Malformed("corrupt IDAT zlib stream"))?;
                #[allow(clippy::cast_possible_truncation)]
                let consumed = (self.decomp.total_in() - before_in) as usize;
                #[allow(clippy::cast_possible_truncation)]
                let produced = (self.decomp.total_out() - before_out) as usize;
                self.chunk_offset += consumed;
                dst = &mut dst[produced..];
                match status {
                    Status::StreamEnd => {
                        self.finished = true;
                        if !dst.is_empty() {
                            return Err(Error::Malformed(
                                "IDAT zlib stream ended with missing scanline bytes",
                            ));
                        }
                    }
                    Status::Ok | Status::BufError => {
                        if consumed == 0 && produced == 0 {
                            return Err(Error::Malformed("truncated IDAT zlib stream"));
                        }
                    }
                }
            } else {
                self.refill()?;
            }
        }
        Ok(())
    }

    /// Drain and verify the zlib trailer (Adler-32) and every remaining `IDAT`
    /// chunk CRC through `IEND` so truncated or corrupted tails are never
    /// silently accepted.
    fn finish_and_verify_tail(mut self) -> Result<(), Error> {
        if self.buf_pos < self.buf_len {
            return Err(Error::Malformed("trailing uncompressed bytes in IDAT"));
        }
        let mut drain = [0_u8; 256];
        while !self.finished {
            let input = self.current_input()?;
            let before_in = self.decomp.total_in();
            let before_out = self.decomp.total_out();
            let status = self
                .decomp
                .decompress(input, &mut drain, FlushDecompress::None)
                .map_err(|_| Error::Malformed("corrupt IDAT zlib trailer"))?;
            #[allow(clippy::cast_possible_truncation)]
            let consumed = (self.decomp.total_in() - before_in) as usize;
            #[allow(clippy::cast_possible_truncation)]
            let produced = (self.decomp.total_out() - before_out) as usize;
            self.chunk_offset += consumed;
            if produced > 0 {
                return Err(Error::Malformed("extra decompressed data in IDAT stream"));
            }
            match status {
                Status::StreamEnd => self.finished = true,
                Status::Ok | Status::BufError => {
                    if consumed == 0 {
                        return Err(Error::Malformed("truncated IDAT zlib trailer"));
                    }
                }
            }
        }
        // Verify CRC-32 of any trailing empty or padding IDAT chunks.
        while self.chunk_index < self.chunks.len() {
            let _ = self.current_input()?;
            self.chunk_index += 1;
            self.chunk_offset = 0;
        }
        Ok(())
    }
}

/// Unpack one unfiltered raw scanline into 8-bit decoded pixels (`dst_u8`).
#[allow(clippy::too_many_lines)]
fn unpack_row_u8(
    meta: &PngMetadata<'_>,
    width: usize,
    raw: &[u8],
    dst: &mut [u8],
) -> Result<(), Error> {
    let depth = meta.ihdr.bit_depth;
    match meta.ihdr.color_type {
        ColorType::Grayscale => {
            let trns = match meta.trns {
                Some(Trns::Gray(v)) => Some(v),
                _ => None,
            };
            match (depth, trns) {
                (8, None) => dst[..width].copy_from_slice(&raw[..width]),
                (8, Some(t)) => {
                    for (x, &g) in raw[..width].iter().enumerate() {
                        dst[x * 2] = g;
                        dst[x * 2 + 1] = if u16::from(g) == t { 0 } else { 255 };
                    }
                }
                (1 | 2 | 4, _) => {
                    let scale: u8 = match depth {
                        1 => 255,
                        2 => 85,
                        4 => 17,
                        _ => unreachable!(),
                    };
                    let mask: u8 = (1_u8 << depth) - 1;
                    let ppb = 8 / usize::from(depth);
                    let mut out_i = 0;
                    for x in 0..width {
                        let byte = raw[x / ppb];
                        let shift = 8 - usize::from(depth) * ((x % ppb) + 1);
                        let raw_val = (byte >> shift) & mask;
                        let scaled = raw_val * scale;
                        dst[out_i] = scaled;
                        out_i += 1;
                        if let Some(t) = trns {
                            dst[out_i] = if u16::from(raw_val) == t { 0 } else { 255 };
                            out_i += 1;
                        }
                    }
                }
                _ => unreachable!("16-bit grayscale uses unpack_row_u16"),
            }
        }
        ColorType::GrayscaleAlpha => {
            dst[..width * 2].copy_from_slice(&raw[..width * 2]);
        }
        ColorType::Truecolor => match meta.trns {
            None => dst[..width * 3].copy_from_slice(&raw[..width * 3]),
            Some(Trns::Rgb([tr, tg, tb])) => {
                for (x, px) in raw[..width * 3].as_chunks::<3>().0.iter().enumerate() {
                    let base = x * 4;
                    dst[base] = px[0];
                    dst[base + 1] = px[1];
                    dst[base + 2] = px[2];
                    dst[base + 3] = if u16::from(px[0]) == tr
                        && u16::from(px[1]) == tg
                        && u16::from(px[2]) == tb
                    {
                        0
                    } else {
                        255
                    };
                }
            }
            Some(_) => return Err(Error::Malformed("mismatched tRNS for truecolor")),
        },
        ColorType::TruecolorAlpha => {
            dst[..width * 4].copy_from_slice(&raw[..width * 4]);
        }
        ColorType::Indexed => {
            let palette = meta
                .palette
                .ok_or(Error::Malformed("indexed PNG missing PLTE"))?;
            let entries = palette.len() / 3;
            let trns_slice = match meta.trns {
                Some(Trns::Palette(slice)) => Some(slice),
                None => None,
                Some(_) => return Err(Error::Malformed("mismatched tRNS for indexed PNG")),
            };
            let mask: u8 = if depth == 8 {
                0xff
            } else {
                (1_u8 << depth) - 1
            };
            let ppb = 8 / usize::from(depth);
            let mut out_i = 0;
            for x in 0..width {
                let idx = usize::from(if depth == 8 {
                    raw[x]
                } else {
                    let byte = raw[x / ppb];
                    let shift = 8 - usize::from(depth) * ((x % ppb) + 1);
                    (byte >> shift) & mask
                });
                if idx >= entries {
                    return Err(Error::Malformed("palette index out of range"));
                }
                let p = idx * 3;
                dst[out_i] = palette[p];
                dst[out_i + 1] = palette[p + 1];
                dst[out_i + 2] = palette[p + 2];
                out_i += 3;
                if let Some(alphas) = trns_slice {
                    dst[out_i] = alphas.get(idx).copied().unwrap_or(255);
                    out_i += 1;
                }
            }
        }
    }
    Ok(())
}

/// Unpack one unfiltered 16-bit big-endian scanline into native-endian `u16` samples.
fn unpack_row_u16(
    meta: &PngMetadata<'_>,
    width: usize,
    raw: &[u8],
    dst: &mut [u16],
) -> Result<(), Error> {
    match meta.ihdr.color_type {
        ColorType::Grayscale => match meta.trns {
            None => {
                for (d, pair) in dst[..width].iter_mut().zip(raw.as_chunks::<2>().0.iter()) {
                    *d = u16::from_be_bytes(*pair);
                }
            }
            Some(Trns::Gray(t)) => {
                for (x, pair) in raw[..width * 2].as_chunks::<2>().0.iter().enumerate() {
                    let g = u16::from_be_bytes(*pair);
                    dst[x * 2] = g;
                    dst[x * 2 + 1] = if g == t { 0 } else { u16::MAX };
                }
            }
            Some(_) => return Err(Error::Malformed("mismatched tRNS for 16-bit grayscale")),
        },
        ColorType::GrayscaleAlpha => {
            for (d, pair) in dst[..width * 2]
                .iter_mut()
                .zip(raw.as_chunks::<2>().0.iter())
            {
                *d = u16::from_be_bytes(*pair);
            }
        }
        ColorType::Truecolor => match meta.trns {
            None => {
                for (d, pair) in dst[..width * 3]
                    .iter_mut()
                    .zip(raw.as_chunks::<2>().0.iter())
                {
                    *d = u16::from_be_bytes(*pair);
                }
            }
            Some(Trns::Rgb([tr, tg, tb])) => {
                for (x, px) in raw[..width * 6].as_chunks::<6>().0.iter().enumerate() {
                    let r = u16::from_be_bytes([px[0], px[1]]);
                    let g = u16::from_be_bytes([px[2], px[3]]);
                    let b = u16::from_be_bytes([px[4], px[5]]);
                    let base = x * 4;
                    dst[base] = r;
                    dst[base + 1] = g;
                    dst[base + 2] = b;
                    dst[base + 3] = if r == tr && g == tg && b == tb {
                        0
                    } else {
                        u16::MAX
                    };
                }
            }
            Some(_) => return Err(Error::Malformed("mismatched tRNS for 16-bit truecolor")),
        },
        ColorType::TruecolorAlpha => {
            for (d, pair) in dst[..width * 4]
                .iter_mut()
                .zip(raw.as_chunks::<2>().0.iter())
            {
                *d = u16::from_be_bytes(*pair);
            }
        }
        ColorType::Indexed => unreachable!("indexed PNG cannot be 16-bit"),
    }
    Ok(())
}

/// Stream a non-interlaced PNG scanline-by-scanline in `O(width)` working memory.
///
/// Only rows in `row_range` are unpacked and delivered to `sink`, while all
/// scanlines and the trailing zlib Adler-32 / remaining `IDAT` CRCs are still
/// validated through `IEND` so truncated or corrupt tails fail closed.
///
/// # Errors
/// Returns [`DecodeError::Png`] on malformed/corrupt data or
/// [`DecodeError::Callback`] if `sink` returns an error.
pub fn decode_streaming_rows<E>(
    bytes: &[u8],
    meta: &PngMetadata<'_>,
    row_range: Range<u32>,
    mut sink: impl FnMut(u32, DecodedRow<'_>) -> Result<(), E>,
) -> Result<(), DecodeError<E>> {
    if meta.ihdr.interlace != InterlaceMethod::None {
        return Err(Error::InvalidOptions("use decode_adam7_rows for interlaced PNG").into());
    }
    let width = usize::try_from(meta.ihdr.width).map_err(|_| Error::Malformed("width overflow"))?;
    let height = meta.ihdr.height;
    let bpp = meta.ihdr.filter_bpp();
    let raw_row_bytes = meta.ihdr.raw_row_bytes_for_width(meta.ihdr.width)?;
    let out_format = OutputFormat::from_metadata(meta);
    let out_samples = width
        .checked_mul(out_format.channels())
        .ok_or(Error::Malformed("row sample count overflow"))?;

    let direct_u8 = meta.ihdr.bit_depth == 8
        && meta.trns.is_none()
        && matches!(
            meta.ihdr.color_type,
            ColorType::Grayscale
                | ColorType::Truecolor
                | ColorType::GrayscaleAlpha
                | ColorType::TruecolorAlpha
        );

    let mut prev_with_filter = vec![0_u8; raw_row_bytes + 1];
    let mut cur_with_filter = vec![0_u8; raw_row_bytes + 1];
    let mut out_u8 = if out_format.is_16bit() || direct_u8 {
        Vec::new()
    } else {
        vec![0_u8; out_samples]
    };
    let mut out_u16 = if out_format.is_16bit() {
        vec![0_u16; out_samples]
    } else {
        Vec::new()
    };

    let mut stream = IdatStream::new(bytes, &meta.idat_chunks);

    for y in 0..height {
        stream.read_exact(&mut cur_with_filter)?;
        let filter_type = cur_with_filter[0];
        let cur_row = &mut cur_with_filter[1..];
        unfilter_row(filter_type, bpp, &prev_with_filter[1..], cur_row)?;

        if row_range.contains(&y) {
            if direct_u8 {
                sink(y, DecodedRow::U8(cur_row)).map_err(DecodeError::Callback)?;
            } else if out_format.is_16bit() {
                unpack_row_u16(meta, width, cur_row, &mut out_u16)?;
                sink(y, DecodedRow::U16(&out_u16)).map_err(DecodeError::Callback)?;
            } else {
                unpack_row_u8(meta, width, cur_row, &mut out_u8)?;
                sink(y, DecodedRow::U8(&out_u8)).map_err(DecodeError::Callback)?;
            }
        }
        std::mem::swap(&mut prev_with_filter, &mut cur_with_filter);
    }

    stream.finish_and_verify_tail()?;
    Ok(())
}

/// The seven Adam7 pass geometries `(x_start, x_step, y_start, y_step)`.
const ADAM7_PASSES: [(u32, u32, u32, u32); 7] = [
    (0, 8, 0, 8),
    (4, 8, 0, 8),
    (0, 4, 4, 8),
    (2, 4, 0, 4),
    (0, 2, 2, 4),
    (1, 2, 0, 2),
    (0, 1, 1, 2),
];

/// Compute the full-frame buffer byte size needed by [`decode_adam7_rows`].
///
/// # Errors
/// Returns [`Error::Malformed`] on arithmetic overflow.
pub fn adam7_frame_bytes(meta: &PngMetadata<'_>) -> Result<usize, Error> {
    let out_format = OutputFormat::from_metadata(meta);
    let sample_bytes = if out_format.is_16bit() { 2_usize } else { 1 };
    let width = usize::try_from(meta.ihdr.width).map_err(|_| Error::Malformed("width overflow"))?;
    let height =
        usize::try_from(meta.ihdr.height).map_err(|_| Error::Malformed("height overflow"))?;
    width
        .checked_mul(height)
        .and_then(|px| px.checked_mul(out_format.channels()))
        .and_then(|s| s.checked_mul(sample_bytes))
        .ok_or(Error::Malformed("Adam7 frame byte count overflow"))
}

/// Decode an Adam7 interlaced PNG into a caller-supplied full-frame buffer
/// (allowing the caller to charge the frame to a `MemoryBudget` before
/// allocation), then emit `row_range` to `sink`.
///
/// # Errors
/// Returns [`DecodeError::Png`] on malformed/corrupt data or
/// [`DecodeError::Callback`] if `sink` returns an error.
#[allow(
    clippy::too_many_lines,
    reason = "Adam7 7-pass reconstruction and full-frame delivery"
)]
pub fn decode_adam7_rows<E>(
    bytes: &[u8],
    meta: &PngMetadata<'_>,
    row_range: Range<u32>,
    mut alloc_u8: impl FnMut(usize) -> Result<Vec<u8>, E>,
    mut alloc_u16: impl FnMut(usize) -> Result<Vec<u16>, E>,
    mut sink: impl FnMut(u32, DecodedRow<'_>) -> Result<(), E>,
) -> Result<(), DecodeError<E>> {
    if meta.ihdr.interlace != InterlaceMethod::Adam7 {
        return Err(
            Error::InvalidOptions("use decode_streaming_rows for non-interlaced PNG").into(),
        );
    }
    let width = meta.ihdr.width;
    let height = meta.ihdr.height;
    let width_usize = usize::try_from(width).map_err(|_| Error::Malformed("width overflow"))?;
    let height_usize = usize::try_from(height).map_err(|_| Error::Malformed("height overflow"))?;
    let out_format = OutputFormat::from_metadata(meta);
    let channels = out_format.channels();
    let row_samples = width_usize
        .checked_mul(channels)
        .ok_or(Error::Malformed("row sample count overflow"))?;
    let total_samples = row_samples
        .checked_mul(height_usize)
        .ok_or(Error::Malformed("frame sample count overflow"))?;

    let bpp = meta.ihdr.filter_bpp();
    let max_raw_row = meta.ihdr.raw_row_bytes_for_width(width)?;
    let mut prev_row = vec![0_u8; max_raw_row];
    let mut cur_with_filter = vec![0_u8; max_raw_row + 1];

    let mut frame_u8 = if out_format.is_16bit() {
        Vec::new()
    } else {
        alloc_u8(total_samples).map_err(DecodeError::Callback)?
    };
    let mut frame_u16 = if out_format.is_16bit() {
        alloc_u16(total_samples).map_err(DecodeError::Callback)?
    } else {
        Vec::new()
    };
    let mut pass_u8 = if out_format.is_16bit() {
        Vec::new()
    } else {
        vec![0_u8; row_samples]
    };
    let mut pass_u16 = if out_format.is_16bit() {
        vec![0_u16; row_samples]
    } else {
        Vec::new()
    };

    let mut stream = IdatStream::new(bytes, &meta.idat_chunks);

    for (x_start, x_step, y_start, y_step) in ADAM7_PASSES {
        if width <= x_start || height <= y_start {
            continue;
        }
        let pass_w = (width - x_start).div_ceil(x_step);
        let pass_h = (height - y_start).div_ceil(y_step);
        let pass_w_usize =
            usize::try_from(pass_w).map_err(|_| Error::Malformed("pass width overflow"))?;
        let pass_raw_bytes = meta.ihdr.raw_row_bytes_for_width(pass_w)?;
        prev_row[..pass_raw_bytes].fill(0);

        for py in 0..pass_h {
            stream.read_exact(&mut cur_with_filter[..=pass_raw_bytes])?;
            let filter_type = cur_with_filter[0];
            let cur_row = &mut cur_with_filter[1..=pass_raw_bytes];
            unfilter_row(filter_type, bpp, &prev_row[..pass_raw_bytes], cur_row)?;

            let dst_y = usize::try_from(y_start + py * y_step)
                .map_err(|_| Error::Malformed("Adam7 y overflow"))?;
            let row_base = dst_y * row_samples;
            let x_start_u = x_start as usize;
            let x_step_u = x_step as usize;

            if out_format.is_16bit() {
                let pass_samples = pass_w_usize * channels;
                unpack_row_u16(meta, pass_w_usize, cur_row, &mut pass_u16[..pass_samples])?;
                for px in 0..pass_w_usize {
                    let dst_off = row_base + (x_start_u + px * x_step_u) * channels;
                    let src_off = px * channels;
                    frame_u16[dst_off..dst_off + channels]
                        .copy_from_slice(&pass_u16[src_off..src_off + channels]);
                }
            } else {
                let pass_samples = pass_w_usize * channels;
                unpack_row_u8(meta, pass_w_usize, cur_row, &mut pass_u8[..pass_samples])?;
                for px in 0..pass_w_usize {
                    let dst_off = row_base + (x_start_u + px * x_step_u) * channels;
                    let src_off = px * channels;
                    frame_u8[dst_off..dst_off + channels]
                        .copy_from_slice(&pass_u8[src_off..src_off + channels]);
                }
            }

            prev_row[..pass_raw_bytes].copy_from_slice(cur_row);
        }
    }

    stream.finish_and_verify_tail()?;

    for y in row_range {
        let row_base = (y as usize) * row_samples;
        if out_format.is_16bit() {
            sink(
                y,
                DecodedRow::U16(&frame_u16[row_base..row_base + row_samples]),
            )
            .map_err(DecodeError::Callback)?;
        } else {
            sink(
                y,
                DecodedRow::U8(&frame_u8[row_base..row_base + row_samples]),
            )
            .map_err(DecodeError::Callback)?;
        }
    }
    Ok(())
}
