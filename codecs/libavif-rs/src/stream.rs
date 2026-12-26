// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/stream.c.
// The C entry points are in `c_api.rs`.

//! Big-endian readers and writers for ISO base media files.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, clippy::all)]

use core::fmt;

use crate::types::*;

/// Reads bytes and bits from a slice.
///
/// Bits come from the most significant to the least significant one of a byte. The
/// methods that read bytes need a position between two bytes.
pub(crate) struct Reader<'a> {
    pub data: &'a [u8],
    /// The number of bytes that were read, including a byte that was read in part.
    pub offset: usize,
    /// How many bits of the byte before `offset` were read, or zero for all.
    pub used_bits: usize,
}

/// Why a [`Reader`] stopped. The messages are those of the C code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReadError {
    Skip { size: usize },
    Read { size: usize },
    UnsupportedFactor(u64),
    NoTerminator,
    EmptyChildBox,
    BoxSizeOverflow,
    ChildBoxTooLarge,
    Version { expected: u8, actual: u8 },
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Skip { size } => write!(f, "Failed to skip {size} bytes, truncated data?"),
            Self::Read { size } => write!(f, "Failed to read {size} bytes, truncated data?"),
            Self::UnsupportedFactor(factor) => write!(
                f,
                "Failed to read UX8 value; Unsupported UX8 factor [{factor}]"
            ),
            Self::NoTerminator => {
                f.write_str("Failed to find a NULL terminator when reading a string")
            }
            Self::EmptyChildBox => f.write_str("Non-top-level box with size 0"),
            Self::BoxSizeOverflow => f.write_str("Header size overflow check failure"),
            Self::ChildBoxTooLarge => f.write_str("Child box too large, possibly truncated data"),
            Self::Version { expected, actual } => {
                write!(f, "Expecting box version {expected}, got version {actual}")
            }
        }
    }
}

impl<'a> Reader<'a> {
    /// The bytes that were not read yet.
    pub fn remaining(&self) -> &'a [u8] {
        &self.data[self.offset..]
    }

    /// Moves to an offset, but not beyond the end. After a part of a byte, the rest
    /// of the bits come from the byte before the new offset, which must exist.
    pub fn set_offset(&mut self, offset: usize) {
        self.offset = offset.min(self.data.len());
    }

    pub fn skip(&mut self, size: usize) -> Result<(), ReadError> {
        self.take(size).ok_or(ReadError::Skip { size })?;
        Ok(())
    }

    pub fn read(&mut self, size: usize) -> Result<&'a [u8], ReadError> {
        self.take(size).ok_or(ReadError::Read { size })
    }

    pub fn read_array<const N: usize>(&mut self) -> Result<[u8; N], ReadError> {
        let (&bytes, _) = self
            .remaining()
            .split_first_chunk()
            .ok_or(ReadError::Read { size: N })?;
        self.offset += N;
        Ok(bytes)
    }

    pub fn read_u16(&mut self) -> Result<u16, ReadError> {
        self.read_array().map(u16::from_be_bytes)
    }

    pub fn read_u32(&mut self) -> Result<u32, ReadError> {
        self.read_array().map(u32::from_be_bytes)
    }

    pub fn read_u64(&mut self) -> Result<u64, ReadError> {
        self.read_array().map(u64::from_be_bytes)
    }

    /// Reads an integer of `size` bytes: 0, 1, 2, 4 or 8. Without bytes it is zero.
    pub fn read_uint(&mut self, size: u64) -> Result<u64, ReadError> {
        match size {
            0 => Ok(0),
            1 => self.read_array().map(|[byte]| byte.into()),
            2 => self.read_u16().map(u64::from),
            4 => self.read_u32().map(u64::from),
            8 => self.read_u64(),
            _ => Err(ReadError::UnsupportedFactor(size)),
        }
    }

    pub fn skip_bits(&mut self, mut count: usize) -> Result<(), ReadError> {
        if self.used_bits != 0 {
            let padding = count.min(8 - self.used_bits);
            self.used_bits = (self.used_bits + padding) % 8;
            count -= padding;
            if count == 0 {
                return Ok(());
            }
        }
        self.skip(count.div_ceil(8))?;
        self.used_bits = count % 8;
        Ok(())
    }

    /// Reads an integer of at most 32 bits.
    pub fn read_bits(&mut self, mut count: usize) -> Result<u32, ReadError> {
        let mut value = 0;
        while count != 0 {
            if self.used_bits == 0 {
                self.skip(1)?;
            }
            let taken = count.min(8 - self.used_bits);
            self.used_bits += taken;
            count -= taken;
            let byte = u32::from(self.data[self.offset - 1]);
            let bits = byte >> (8 - self.used_bits) & ((1 << taken) - 1);
            value |= bits << count;
            self.used_bits %= 8;
        }
        Ok(value)
    }

    /// Reads a string and its terminator. The result does not have the terminator.
    pub fn read_string(&mut self) -> Result<&'a [u8], ReadError> {
        let remaining = self.remaining();
        let length = remaining
            .iter()
            .position(|&byte| byte == 0)
            .ok_or(ReadError::NoTerminator)?;
        self.offset += length + 1;
        Ok(&remaining[..length])
    }

    /// Reads the header of a box that may have more content than the remaining bytes.
    /// Only a box at the top level can extend to the end of the file.
    pub fn read_box_header_partial(&mut self, top_level: bool) -> Result<avifBoxHeader, ReadError> {
        let start = self.offset;
        let small_size = self.read_u32()?;
        let box_type = self.read_array()?;
        let size = match small_size {
            1 => self.read_u64()?,
            size => size.into(),
        };
        let usertype = match &box_type {
            b"uuid" => self.read_array()?,
            _ => [0; 16],
        };
        let content_size = if size != 0 {
            size.checked_sub((self.offset - start) as u64)
                .and_then(|size| usize::try_from(size).ok())
                .ok_or(ReadError::BoxSizeOverflow)?
        } else if top_level {
            0
        } else {
            return Err(ReadError::EmptyChildBox);
        };
        Ok(avifBoxHeader {
            isSizeZeroBox: (size == 0).into(),
            size: content_size,
            type_0: box_type,
            usertype,
        })
    }

    /// Reads the header of a box that is in another box.
    pub fn read_box_header(&mut self) -> Result<avifBoxHeader, ReadError> {
        let header = self.read_box_header_partial(false)?;
        if header.size > self.remaining().len() {
            return Err(ReadError::ChildBoxTooLarge);
        }
        Ok(header)
    }

    pub fn read_version_and_flags(&mut self) -> Result<(u8, u32), ReadError> {
        let [version, flags @ ..] = self.read_array::<4>()?;
        let [high, middle, low] = flags;
        Ok((version, u32::from_be_bytes([0, high, middle, low])))
    }

    /// Reads the version and the flags of a box, and returns the flags.
    pub fn read_flags_of_version(&mut self, expected: u8) -> Result<u32, ReadError> {
        let (actual, flags) = self.read_version_and_flags()?;
        if actual != expected {
            return Err(ReadError::Version { expected, actual });
        }
        Ok(flags)
    }

    fn take(&mut self, size: usize) -> Option<&'a [u8]> {
        let bytes = self.remaining().get(..size)?;
        self.offset += size;
        Some(bytes)
    }
}

/// The memory that a [`Writer`] fills.
pub(crate) trait Buffer {
    fn as_slice(&self) -> &[u8];

    fn as_mut_slice(&mut self) -> &mut [u8];

    /// Makes the buffer at least `size` bytes long. The new bytes are zero.
    fn grow(&mut self, size: usize) -> Result<(), avifResult>;

    /// Changes the size to a smaller one.
    fn truncate(&mut self, size: usize);
}

/// A buffer for a part of a file. It does not become larger than its content.
impl Buffer for Vec<u8> {
    fn as_slice(&self) -> &[u8] {
        self
    }

    fn as_mut_slice(&mut self) -> &mut [u8] {
        self
    }

    fn grow(&mut self, size: usize) -> Result<(), avifResult> {
        self.try_reserve(size.saturating_sub(self.len()))
            .map_err(|_| AVIF_RESULT_OUT_OF_MEMORY)?;
        self.resize(size, 0);
        Ok(())
    }

    fn truncate(&mut self, size: usize) {
        self.truncate(size);
    }
}

/// The version and the flags of a full box.
pub(crate) type FullBox = (u8, u32);

/// Writes bytes and bits to a buffer that grows. The errors are `avifResult` codes.
///
/// The order of the bits is that of [`Reader`].
pub(crate) struct Writer<B> {
    /// Can contain unused bytes at its end until [`finish`](Self::finish).
    pub buffer: B,
    /// The number of bytes that were written, including a byte that was written in
    /// part.
    pub offset: usize,
    /// How many bits of the byte before `offset` were written, or zero for all.
    pub used_bits: usize,
}

/// A part of a file that `write` makes.
pub(crate) fn write_part(
    write: impl FnOnce(&mut Writer<Vec<u8>>) -> Result<(), avifResult>,
) -> Result<Vec<u8>, avifResult> {
    let mut writer = Writer::new(Vec::new());
    write(&mut writer)?;
    Ok(writer.buffer)
}

impl<B: Buffer> Writer<B> {
    /// A writer that starts at the first byte of the buffer.
    pub fn new(buffer: B) -> Self {
        Self {
            buffer,
            offset: 0,
            used_bits: 0,
        }
    }

    /// The bytes before the offset.
    pub fn written(&self) -> &[u8] {
        &self.buffer.as_slice()[..self.offset]
    }

    /// Moves to an offset, but not beyond the end of the buffer. After a part of a
    /// byte, the rest of the bits go to the byte before the new offset, which must
    /// exist.
    pub fn set_offset(&mut self, offset: usize) {
        self.offset = offset.min(self.buffer.as_slice().len());
    }

    /// Removes the bytes after the offset from the buffer.
    pub fn finish(&mut self) {
        self.buffer.truncate(self.offset);
    }

    pub fn write(&mut self, bytes: &[u8]) -> Result<(), avifResult> {
        self.advance(bytes.len())?.copy_from_slice(bytes);
        Ok(())
    }

    pub fn write_zeros(&mut self, count: usize) -> Result<(), avifResult> {
        self.advance(count)?.fill(0);
        Ok(())
    }

    pub fn write_u8(&mut self, value: u8) -> Result<(), avifResult> {
        self.write(&[value])
    }

    pub fn write_u16(&mut self, value: u16) -> Result<(), avifResult> {
        self.write(&value.to_be_bytes())
    }

    pub fn write_u32(&mut self, value: u32) -> Result<(), avifResult> {
        self.write(&value.to_be_bytes())
    }

    pub fn write_u64(&mut self, value: u64) -> Result<(), avifResult> {
        self.write(&value.to_be_bytes())
    }

    /// Writes an integer of `count` bits.
    pub fn write_bits(&mut self, value: u32, mut count: usize) -> Result<(), avifResult> {
        if count < 32 && value >> count != 0 {
            return Err(AVIF_RESULT_INVALID_ARGUMENT);
        }
        while count != 0 {
            if self.used_bits == 0 {
                self.write(&[0])?;
            }
            let taken = count.min(8 - self.used_bits);
            self.used_bits += taken;
            count -= taken;
            // The value has only zeros above its 32 bits.
            let bits = (u64::from(value) >> count.min(63)) as u8 & (0xff >> (8 - taken));
            self.buffer.as_mut_slice()[self.offset - 1] |= bits << (8 - self.used_bits);
            self.used_bits %= 8;
        }
        Ok(())
    }

    /// Writes a box with the content that `write` makes.
    pub fn write_box(
        &mut self,
        box_type: &[u8; 4],
        write: impl FnOnce(&mut Self) -> Result<(), avifResult>,
    ) -> Result<(), avifResult> {
        self.write_any_box(box_type, None, write)
    }

    /// Writes a box that has a version and flags before its content.
    pub fn write_full_box(
        &mut self,
        box_type: &[u8; 4],
        version_and_flags: FullBox,
        write: impl FnOnce(&mut Self) -> Result<(), avifResult>,
    ) -> Result<(), avifResult> {
        self.write_any_box(box_type, Some(version_and_flags), write)
    }

    fn write_any_box(
        &mut self,
        box_type: &[u8; 4],
        version_and_flags: Option<FullBox>,
        write: impl FnOnce(&mut Self) -> Result<(), avifResult>,
    ) -> Result<(), avifResult> {
        let marker = self.offset;
        self.start_box(*box_type, 0, version_and_flags)?;
        write(self)?;
        self.finish_box(marker)
    }

    /// Writes the header of a box. The offset before is the marker for
    /// [`finish_box`](Self::finish_box).
    pub fn start_box(
        &mut self,
        box_type: [u8; 4],
        content_size: usize,
        version_and_flags: Option<FullBox>,
    ) -> Result<(), avifResult> {
        let mut header = [0; 12];
        let mut header_size = 8_usize;
        if let Some((version, flags)) = version_and_flags {
            header_size = 12;
            header[8..].copy_from_slice(&(flags & 0xff_ffff).to_be_bytes());
            header[8] = version;
        }
        let size = header_size.wrapping_add(content_size) as u32;
        header[..4].copy_from_slice(&size.to_be_bytes());
        header[4..8].copy_from_slice(&box_type);
        self.write(&header[..header_size])
    }

    /// Stores the size of a box that ends at the offset.
    pub fn finish_box(&mut self, marker: avifBoxMarker) -> Result<(), avifResult> {
        let size = self.offset.wrapping_sub(marker);
        if size < 8 {
            return Err(AVIF_RESULT_INTERNAL_ERROR);
        }
        let size = u32::try_from(size).map_err(|_| AVIF_RESULT_INVALID_ARGUMENT)?;
        self.overwrite_u32(marker, size);
        Ok(())
    }

    /// Replaces four bytes that were written before.
    pub fn overwrite_u32(&mut self, offset: usize, value: u32) {
        self.buffer.as_mut_slice()[offset..][..4].copy_from_slice(&value.to_be_bytes());
    }

    /// Makes the buffer large enough for `size` more bytes.
    pub fn reserve(&mut self, size: usize) -> Result<(), avifResult> {
        let needed = self
            .offset
            .checked_add(size)
            .ok_or(AVIF_RESULT_OUT_OF_MEMORY)?;
        if needed <= self.buffer.as_slice().len() {
            return Ok(());
        }
        self.buffer.grow(needed)
    }

    /// The next `size` bytes, which count as written from now on.
    fn advance(&mut self, size: usize) -> Result<&mut [u8], avifResult> {
        self.reserve(size)?;
        let start = self.offset;
        self.offset += size;
        Ok(&mut self.buffer.as_mut_slice()[start..][..size])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reader(data: &[u8]) -> Reader<'_> {
        Reader {
            data,
            offset: 0,
            used_bits: 0,
        }
    }

    #[test]
    fn bits_can_cross_bytes() {
        let mut reader = reader(&[0b1010_0101, 0xff, 0x0f, 0x80]);
        assert_eq!(reader.read_bits(3), Ok(0b101));
        assert_eq!(reader.read_bits(9), Ok(0b0_0101_1111));
        assert_eq!(reader.skip_bits(8), Ok(()));
        assert_eq!(reader.read_bits(5), Ok(0b11111));
        assert_eq!((reader.offset, reader.used_bits), (4, 1));
        assert_eq!(reader.read_bits(8), Err(ReadError::Skip { size: 1 }));
    }

    #[test]
    fn box_headers_have_three_sizes() {
        let mut child = reader(b"\0\0\0\x09abcd!");
        let header = child.read_box_header().unwrap();
        assert_eq!((header.size, header.type_0), (1, *b"abcd"));

        let mut large = reader(b"\0\0\0\x01uuid\0\0\0\0\0\0\0\x210123456789abcdef!");
        let header = large.read_box_header().unwrap();
        assert_eq!((header.size, header.usertype), (1, *b"0123456789abcdef"));

        let to_the_end = b"\0\0\0\0mdat";
        let header = reader(to_the_end).read_box_header_partial(true).unwrap();
        assert_eq!((header.size, header.isSizeZeroBox), (0, AVIF_TRUE));
        assert_eq!(
            reader(to_the_end).read_box_header().err(),
            Some(ReadError::EmptyChildBox)
        );
    }

    #[test]
    fn box_headers_with_a_wrong_size_are_errors() {
        let error = |data| reader(data).read_box_header().err();
        assert_eq!(error(b"\0\0\0\x07abcd"), Some(ReadError::BoxSizeOverflow));
        assert_eq!(error(b"\0\0\0\x09abcd"), Some(ReadError::ChildBoxTooLarge));
        assert_eq!(error(b"\0\0\0\x09ab"), Some(ReadError::Read { size: 4 }));
    }

    #[test]
    fn strings_need_a_terminator() {
        let mut reader = reader(b"abc\0def");
        assert_eq!(reader.read_string(), Ok(&b"abc"[..]));
        assert_eq!(reader.offset, 4);
        assert_eq!(reader.read_string(), Err(ReadError::NoTerminator));
        assert_eq!(reader.offset, 4);
    }

    #[test]
    fn other_versions_are_errors() {
        let mut reader = reader(&[1, 2, 3, 4, 1, 0, 0, 0]);
        assert_eq!(reader.read_flags_of_version(1), Ok(0x020304));
        let error = reader.read_flags_of_version(0).unwrap_err();
        assert_eq!(error.to_string(), "Expecting box version 0, got version 1");
    }
}
