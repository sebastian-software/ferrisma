//! Byte-stuffed JPEG bitstream writer and marker emitters with incremental
//! `max_output_bytes` enforcement.

use crate::error::Error;
use crate::huffman::HuffmanTable;
use crate::tables::UNZIGZAG;

/// Maximum bytes of ICC profile data per `APP2` `ICC_PROFILE\0` chunk:
/// `65535 - 2 (length) - 12 ("ICC_PROFILE\0") - 2 (seq, count) = 65519`.
const MAX_ICC_CHUNK_BYTES: usize = 65_519;

/// Maximum raw TIFF EXIF payload inside a single JPEG `APP1` segment:
/// `65535 - 2 (length) - 6 ("Exif\0\0") = 65527`.
pub const MAX_EXIF_PAYLOAD_BYTES: usize = 65_527;

/// Maximum standard UTF-8 XMP payload inside a single JPEG `APP1` segment
/// (Adobe XMP Specification Part 3: 65,502 bytes).
pub const MAX_XMP_PAYLOAD_BYTES: usize = 65_502;

const JPEG_EXIF_PREFIX: &[u8] = b"Exif\0\0";
const JPEG_XMP_PREFIX: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
const JPEG_ICC_PREFIX: &[u8] = b"ICC_PROFILE\0";

/// Byte-stuffed JPEG output writer enforcing `max_output_bytes` incrementally.
pub struct BitWriter {
    buf: Vec<u8>,
    max_output_bytes: usize,
    bit_buf: u64,
    bit_count: u32,
}

impl BitWriter {
    /// Create a writer with an initial capacity hint and hard byte ceiling.
    ///
    /// # Errors
    /// Returns [`Error::Allocation`] if initial reservation fails.
    pub fn with_capacity(initial_cap: usize, max_output_bytes: usize) -> Result<Self, Error> {
        let mut buf = Vec::new();
        let cap = initial_cap.min(max_output_bytes);
        if buf.try_reserve(cap).is_err() {
            return Err(Error::Allocation);
        }
        Ok(Self {
            buf,
            max_output_bytes,
            bit_buf: 0,
            bit_count: 0,
        })
    }

    #[inline]
    fn ensure_room(&mut self, extra: usize) -> Result<(), Error> {
        let needed = self
            .buf
            .len()
            .checked_add(extra)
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
        if self.buf.try_reserve(extra).is_err() {
            return Err(Error::Allocation);
        }
        Ok(())
    }

    /// Write raw marker/header bytes (no `0xFF` stuffing).
    pub fn write_bytes(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.ensure_room(bytes.len())?;
        self.buf.extend_from_slice(bytes);
        Ok(())
    }

    /// Write a single raw byte (no `0xFF` stuffing).
    #[inline]
    pub fn write_u8(&mut self, b: u8) -> Result<(), Error> {
        self.ensure_room(1)?;
        self.buf.push(b);
        Ok(())
    }

    /// Write a big-endian `u16` (no `0xFF` stuffing).
    #[inline]
    pub fn write_u16_be(&mut self, v: u16) -> Result<(), Error> {
        self.write_bytes(&v.to_be_bytes())
    }

    /// Emit `nbits` (`1..=16`) from the low bits of `bits` into the entropy
    /// stream with JPEG `0xFF -> 0xFF 0x00` byte stuffing.
    #[inline]
    pub fn write_bits(&mut self, bits: u16, nbits: u8) -> Result<(), Error> {
        debug_assert!(nbits <= 16);
        if nbits == 0 {
            return Ok(());
        }
        let n = u32::from(nbits);
        let mask = (1u64 << n) - 1;
        self.bit_buf = (self.bit_buf << n) | (u64::from(bits) & mask);
        self.bit_count += n;
        if self.bit_count >= 32 {
            self.drain_bytes()?;
        }
        Ok(())
    }

    #[inline]
    fn drain_bytes(&mut self) -> Result<(), Error> {
        while self.bit_count >= 8 {
            self.bit_count -= 8;
            #[allow(clippy::cast_possible_truncation)]
            let byte = (self.bit_buf >> self.bit_count) as u8;
            if byte == 0xFF {
                self.ensure_room(2)?;
                self.buf.push(0xFF);
                self.buf.push(0x00);
            } else {
                self.ensure_room(1)?;
                self.buf.push(byte);
            }
        }
        // Keep only the remaining low bits.
        if self.bit_count == 0 {
            self.bit_buf = 0;
        } else {
            self.bit_buf &= (1u64 << self.bit_count) - 1;
        }
        Ok(())
    }

    /// Flush remaining buffered entropy bits padded with `1`-bits to a byte
    /// boundary (ITU-T.81 §F.1.2.3).
    pub fn flush_bits(&mut self) -> Result<(), Error> {
        self.drain_bytes()?;
        if self.bit_count > 0 {
            let pad = 8 - self.bit_count;
            #[allow(clippy::cast_possible_truncation)]
            let byte = ((self.bit_buf << pad) | ((1u64 << pad) - 1)) as u8;
            if byte == 0xFF {
                self.ensure_room(2)?;
                self.buf.push(0xFF);
                self.buf.push(0x00);
            } else {
                self.ensure_room(1)?;
                self.buf.push(byte);
            }
            self.bit_buf = 0;
            self.bit_count = 0;
        }
        Ok(())
    }

    /// Write `SOI` (`0xFF 0xD8`).
    pub fn write_soi(&mut self) -> Result<(), Error> {
        self.write_bytes(&[0xFF, 0xD8])
    }

    /// Write `EOI` (`0xFF 0xD9`).
    pub fn write_eoi(&mut self) -> Result<(), Error> {
        self.write_bytes(&[0xFF, 0xD9])
    }

    /// Write standard `APP0` JFIF 1.01 marker (1:1 aspect ratio, no thumbnail).
    pub fn write_jfif_app0(&mut self) -> Result<(), Error> {
        self.write_bytes(&[
            0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00, 0x01, 0x01, 0x00, 0x00, 0x01,
            0x00, 0x01, 0x00, 0x00,
        ])
    }

    /// Write `APP1` EXIF segment (`Exif\0\0` + raw TIFF payload).
    pub fn write_exif_app1(&mut self, tiff: &[u8]) -> Result<(), Error> {
        if tiff.is_empty() {
            return Ok(());
        }
        if tiff.len() > MAX_EXIF_PAYLOAD_BYTES {
            return Err(Error::InvalidOptions(
                "EXIF payload exceeds JPEG APP1 65527-byte limit",
            ));
        }
        let seg_len = u16::try_from(2 + JPEG_EXIF_PREFIX.len() + tiff.len())
            .map_err(|_| Error::InvalidOptions("EXIF segment length overflow"))?;
        self.write_bytes(&[0xFF, 0xE1])?;
        self.write_u16_be(seg_len)?;
        self.write_bytes(JPEG_EXIF_PREFIX)?;
        self.write_bytes(tiff)
    }

    /// Write `APP1` standard XMP segment (`http://ns.adobe.com/xap/1.0/\0` + UTF-8 XML).
    pub fn write_xmp_app1(&mut self, xmp: &[u8]) -> Result<(), Error> {
        if xmp.is_empty() {
            return Ok(());
        }
        if xmp.len() > MAX_XMP_PAYLOAD_BYTES {
            return Err(Error::InvalidOptions(
                "XMP payload exceeds JPEG APP1 65502-byte limit",
            ));
        }
        let seg_len = u16::try_from(2 + JPEG_XMP_PREFIX.len() + xmp.len())
            .map_err(|_| Error::InvalidOptions("XMP segment length overflow"))?;
        self.write_bytes(&[0xFF, 0xE1])?;
        self.write_u16_be(seg_len)?;
        self.write_bytes(JPEG_XMP_PREFIX)?;
        self.write_bytes(xmp)
    }

    /// Write one or more `APP2` `ICC_PROFILE\0` segments (1-based chunk index/count).
    pub fn write_icc_app2(&mut self, icc: &[u8]) -> Result<(), Error> {
        if icc.is_empty() {
            return Ok(());
        }
        let chunk_count = icc.len().div_ceil(MAX_ICC_CHUNK_BYTES);
        let total = u8::try_from(chunk_count)
            .map_err(|_| Error::InvalidOptions("ICC profile exceeds 255 JPEG APP2 chunks"))?;
        for (i, chunk) in icc.chunks(MAX_ICC_CHUNK_BYTES).enumerate() {
            let seq = u8::try_from(i + 1)
                .map_err(|_| Error::InvalidOptions("ICC chunk index overflow"))?;
            let seg_len = u16::try_from(2 + JPEG_ICC_PREFIX.len() + 2 + chunk.len())
                .map_err(|_| Error::InvalidOptions("ICC segment length overflow"))?;
            self.write_bytes(&[0xFF, 0xE2])?;
            self.write_u16_be(seg_len)?;
            self.write_bytes(JPEG_ICC_PREFIX)?;
            self.write_bytes(&[seq, total])?;
            self.write_bytes(chunk)?;
        }
        Ok(())
    }

    /// Write a `DQT` marker containing both 8-bit quantization tables (`id = 0`
    /// luma, `id = 1` chroma) serialized in zigzag order.
    pub fn write_dqt(
        &mut self,
        luma_natural: &[u8; 64],
        chroma_natural: &[u8; 64],
    ) -> Result<(), Error> {
        // Length = 2 + (1 + 64) * 2 = 132.
        self.write_bytes(&[0xFF, 0xDB, 0x00, 0x84])?;
        self.write_u8(0x00)?; // Pq=0 (8-bit), Tq=0 (luma)
        let mut zz = [0u8; 64];
        for (k, &nat) in UNZIGZAG.iter().enumerate() {
            zz[k] = luma_natural[nat];
        }
        self.write_bytes(&zz)?;
        self.write_u8(0x01)?; // Pq=0 (8-bit), Tq=1 (chroma)
        for (k, &nat) in UNZIGZAG.iter().enumerate() {
            zz[k] = chroma_natural[nat];
        }
        self.write_bytes(&zz)
    }

    /// Write `SOF0` (`0xC0`, baseline) or `SOF2` (`0xC2`, progressive) frame header
    /// for 8-bit 3-component YCbCr (`id = 1, 2, 3`).
    pub fn write_sof(
        &mut self,
        progressive: bool,
        width: u16,
        height: u16,
        h_y: u8,
        v_y: u8,
    ) -> Result<(), Error> {
        let marker = if progressive { 0xC2 } else { 0xC0 };
        self.write_bytes(&[0xFF, marker, 0x00, 0x11, 0x08])?;
        self.write_u16_be(height)?;
        self.write_u16_be(width)?;
        self.write_bytes(&[
            0x03,             // Nf = 3 components
            0x01,             // C1 = Y
            (h_y << 4) | v_y, // H1, V1
            0x00,             // Tq1 = luma quant table 0
            0x02,             // C2 = Cb
            0x11,             // H2=1, V2=1
            0x01,             // Tq2 = chroma quant table 1
            0x03,             // C3 = Cr
            0x11,             // H3=1, V3=1
            0x01,             // Tq3 = chroma quant table 1
        ])
    }

    /// Write a single `DHT` marker (`tc = 0` for DC, `tc = 1` for AC; `th = 0..=3`).
    pub fn write_dht(&mut self, tc: u8, th: u8, table: &HuffmanTable) -> Result<(), Error> {
        let huffval = table.huffval();
        let seg_len = u16::try_from(2 + 1 + 16 + huffval.len())
            .map_err(|_| Error::InvalidOptions("DHT segment length overflow"))?;
        self.write_bytes(&[0xFF, 0xC4])?;
        self.write_u16_be(seg_len)?;
        self.write_u8((tc << 4) | (th & 0x0F))?;
        self.write_bytes(&table.bits[1..=16])?;
        self.write_bytes(huffval)
    }

    /// Write a `SOS` (Start of Scan) header.
    ///
    /// Each entry in `comp_tables` is `(component_id_1based, dc_table_id, ac_table_id)`.
    pub fn write_sos(
        &mut self,
        comp_tables: &[(u8, u8, u8)],
        ss: u8,
        se: u8,
        ah: u8,
        al: u8,
    ) -> Result<(), Error> {
        let ns = u8::try_from(comp_tables.len())
            .map_err(|_| Error::InvalidOptions("SOS component count overflow"))?;
        let seg_len = u16::try_from(6 + 2 * comp_tables.len())
            .map_err(|_| Error::InvalidOptions("SOS segment length overflow"))?;
        self.write_bytes(&[0xFF, 0xDA])?;
        self.write_u16_be(seg_len)?;
        self.write_u8(ns)?;
        for &(cid, td, ta) in comp_tables {
            self.write_u8(cid)?;
            self.write_u8((td << 4) | (ta & 0x0F))?;
        }
        self.write_bytes(&[ss, se, (ah << 4) | (al & 0x0F)])
    }

    /// Consume the writer and return the encoded JPEG byte vector.
    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> {
        self.buf
    }
}
