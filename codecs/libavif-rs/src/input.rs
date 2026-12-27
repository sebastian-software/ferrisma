// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/read.c and upstream/libavif/src/io.c.

//! How the decoder gets the coded data of a file.
//!
//! A file in memory is borrowed. What comes from an [`IoSource`] is copied, and everything that
//! needs a part of it shares the copy.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, missing_docs, clippy::all)]

use core::fmt;
use core::ops::Range;
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::Arc;

use crate::diag::Diagnostics;
use crate::items::{ItemSample, Meta};
use crate::types::*;
use crate::utils::vec_with_capacity;

/// The most that one call of [`IoSource::read_at`] has to read. The decoder can ask for more
/// than a file has, for example for a box that goes to its end.
const MAX_READ_SIZE: usize = 64 * 1024;

/// Outcome of a single [`IoSource::read_at`] call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IoReadStatus {
    /// `n` bytes (`0..=buf.len()`) were written into the destination buffer.
    ///
    /// Returning `Read(0)` signals EOF at the requested `offset`. Returning
    /// fewer than `buf.len()` bytes signals a partial read; the decoder bridge
    /// will keep calling `read_at` at advanced offsets until either libavif's
    /// requested range is filled or `Read(0)` (EOF) is returned.
    Read(usize),
    /// The requested range is not available yet (`AVIF_RESULT_WAITING_ON_IO`).
    WaitingOnIo,
}

/// A file that a [`Decoder`](crate::safe::Decoder) reads. It belongs to the decoder from
/// [`Decoder::set_io`](crate::safe::Decoder::set_io) on.
pub trait IoSource {
    /// Read up to `buf.len()` bytes starting at `offset` into `buf`.
    ///
    /// Contract:
    /// - Return `Ok(IoReadStatus::Read(n))` with `n <= buf.len()`.
    /// - Return `Ok(IoReadStatus::Read(0))` when `offset` is at EOF.
    /// - Return `Ok(IoReadStatus::WaitingOnIo)` when bytes are not yet ready.
    /// - Return `Err(err)` when `offset` is past EOF or an I/O error occurs.
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> io::Result<IoReadStatus>;

    /// Optional upper bound on total byte length (`avifIO::sizeHint`).
    ///
    /// Returning `0` means the size is unknown.
    fn size_hint(&self) -> u64 {
        0
    }
}

impl IoSource for &[u8] {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> io::Result<IoReadStatus> {
        let len = self.len() as u64;
        if offset > len {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "read offset exceeds slice length",
            ));
        }
        let start = offset as usize;
        let available = &self[start..];
        let n = available.len().min(buf.len());
        buf[..n].copy_from_slice(&available[..n]);
        Ok(IoReadStatus::Read(n))
    }

    fn size_hint(&self) -> u64 {
        self.len() as u64
    }
}

impl IoSource for Vec<u8> {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> io::Result<IoReadStatus> {
        let mut slice: &[u8] = self.as_slice();
        slice.read_at(offset, buf)
    }

    fn size_hint(&self) -> u64 {
        self.len() as u64
    }
}

/// Adapter exposing any `std::io::Read + std::io::Seek` stream as an [`IoSource`].
pub struct SeekReader<R> {
    inner: R,
    size_hint: u64,
}

impl<R: Read + Seek> SeekReader<R> {
    /// Wrap `inner`, querying its total length via `SeekFrom::End(0)` for
    /// `size_hint` and past-EOF validation.
    pub fn new(mut inner: R) -> io::Result<Self> {
        let len = inner.seek(SeekFrom::End(0))?;
        inner.seek(SeekFrom::Start(0))?;
        Ok(Self {
            inner,
            size_hint: len,
        })
    }

    /// Wrap `inner` with an explicit `size_hint` (`0` if unknown).
    #[must_use]
    pub fn with_size_hint(inner: R, size_hint: u64) -> Self {
        Self { inner, size_hint }
    }

    /// Consume the adapter and return the inner reader.
    #[must_use]
    pub fn into_inner(self) -> R {
        self.inner
    }
}

impl<R: Read + Seek> IoSource for SeekReader<R> {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> io::Result<IoReadStatus> {
        if self.size_hint > 0 && offset > self.size_hint {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "read offset exceeds stream size",
            ));
        }
        self.inner.seek(SeekFrom::Start(offset))?;
        if buf.is_empty() {
            return Ok(IoReadStatus::Read(0));
        }
        let n = self.inner.read(buf)?;
        Ok(IoReadStatus::Read(n))
    }

    fn size_hint(&self) -> u64 {
        self.size_hint
    }
}

/// Byte extent required to decode a frame (`avifExtent`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Extent {
    /// Starting byte offset in the input stream.
    pub offset: u64,
    /// Length in bytes (`0` means no further I/O reads are expected).
    pub size: usize,
}

/// The file of a decoder.
pub(crate) enum Input<'io> {
    Memory(&'io [u8]),
    Source(SourceReader<'io>),
}

impl<'io> Input<'io> {
    pub fn from_source(source: impl IoSource + 'io) -> Self {
        Self::Source(SourceReader {
            size_hint: source.size_hint(),
            source: Box::new(source),
            buffer: Vec::new(),
            error: None,
        })
    }

    /// The size of the file, or zero if it is not known.
    pub fn size_hint(&self) -> u64 {
        match self {
            Self::Memory(file) => file.len() as u64,
            Self::Source(reader) => reader.size_hint,
        }
    }

    /// Reads bytes from the file. At its end, the result has fewer than `size`.
    pub fn read(&mut self, offset: u64, size: usize) -> Result<&[u8], avifResult> {
        match self {
            Self::Memory(file) => part_of_file(file, offset, size),
            Self::Source(reader) => reader.read(offset, size),
        }
    }

    /// Like [`read`](Self::read), for bytes that stay.
    fn read_bytes(&mut self, offset: u64, size: usize) -> Result<Bytes<'io>, avifResult> {
        match self {
            Self::Memory(file) => part_of_file(file, offset, size).map(Bytes::Borrowed),
            Self::Source(reader) => {
                let bytes = reader.read(offset, size)?;
                let mut copy = vec_with_capacity(bytes.len())?;
                copy.extend_from_slice(bytes);
                Ok(copy.into())
            }
        }
    }

    /// The description of the error that the source has returned last.
    pub fn take_error(&mut self) -> Option<String> {
        match self {
            Self::Memory(_) => None,
            Self::Source(reader) => reader.error.take(),
        }
    }
}

fn part_of_file(file: &[u8], offset: u64, size: usize) -> Result<&[u8], avifResult> {
    let start = usize::try_from(offset).ok();
    let rest = start.and_then(|start| file.get(start..));
    let rest = rest.ok_or(AVIF_RESULT_IO_ERROR)?;
    Ok(&rest[..size.min(rest.len())])
}

pub(crate) struct SourceReader<'io> {
    source: Box<dyn IoSource + 'io>,
    size_hint: u64,
    /// The bytes of the last call
    buffer: Vec<u8>,
    error: Option<String>,
}

impl SourceReader<'_> {
    fn read(&mut self, offset: u64, size: usize) -> Result<&[u8], avifResult> {
        self.error = None;
        self.buffer.clear();
        loop {
            let start = self.buffer.len();
            let offset = offset
                .checked_add(start as u64)
                .ok_or(AVIF_RESULT_IO_ERROR)?;
            let chunk_size = (size - start).min(MAX_READ_SIZE);
            self.buffer
                .try_reserve(chunk_size)
                .map_err(|_| AVIF_RESULT_OUT_OF_MEMORY)?;
            self.buffer.resize(start + chunk_size, 0);
            // This also checks the offset if there is nothing to read.
            let read_size = match self.source.read_at(offset, &mut self.buffer[start..]) {
                Ok(IoReadStatus::Read(read_size)) if read_size <= chunk_size => read_size,
                Ok(IoReadStatus::Read(read_size)) => {
                    self.error = Some(format!(
                        "IoSource reported {read_size} bytes read into a {chunk_size}-byte buffer"
                    ));
                    return Err(AVIF_RESULT_IO_ERROR);
                }
                Ok(IoReadStatus::WaitingOnIo) => return Err(AVIF_RESULT_WAITING_ON_IO),
                Err(error) => {
                    self.error = Some(error.to_string());
                    return Err(AVIF_RESULT_IO_ERROR);
                }
            };
            self.buffer.truncate(start + read_size);
            if read_size == 0 || self.buffer.len() == size {
                return Ok(&self.buffer);
            }
        }
    }
}

/// A part of the file or of a copy. Clones share the memory.
#[derive(Clone)]
pub(crate) enum Bytes<'io> {
    Borrowed(&'io [u8]),
    Shared(Arc<Vec<u8>>, Range<usize>),
}

impl Default for Bytes<'_> {
    fn default() -> Self {
        Self::Borrowed(&[])
    }
}

impl From<Vec<u8>> for Bytes<'_> {
    fn from(bytes: Vec<u8>) -> Self {
        let all = 0..bytes.len();
        Self::Shared(Arc::new(bytes), all)
    }
}

impl Bytes<'_> {
    pub fn as_slice(&self) -> &[u8] {
        match self {
            Self::Borrowed(bytes) => bytes,
            Self::Shared(bytes, range) => &bytes[range.clone()],
        }
    }

    /// Whether both are parts of the same copy, or of the file.
    pub fn shares_memory_with(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Borrowed(_), Self::Borrowed(_)) => true,
            (Self::Shared(a, _), Self::Shared(b, _)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }

    /// `None` if the range is not in the bytes.
    pub fn part(&self, offset: usize, size: usize) -> Option<Self> {
        let range = offset..offset.checked_add(size)?;
        Some(match self {
            Self::Borrowed(bytes) => Self::Borrowed(bytes.get(range)?),
            Self::Shared(bytes, all) => {
                self.as_slice().get(range.clone())?;
                Self::Shared(
                    Arc::clone(bytes),
                    all.start + range.start..all.start + range.end,
                )
            }
        })
    }
}

/// The coded data of one image, or of one layer of it.
pub(crate) struct Sample<'io> {
    /// The item with the data, or zero for a sample of a track
    pub item_id: u32,
    /// The position in the item or in the file
    pub offset: u64,
    pub size: usize,
    /// The layer to show, or [`AVIF_SPATIAL_ID_UNSET`]
    pub spatial_id: u8,
    /// Whether the decoder can start with this sample
    pub is_sync: bool,
    pub data: Bytes<'io>,
    /// Whether `data` or the item has not all bytes yet
    is_partial: bool,
}

impl<'io> Sample<'io> {
    pub fn in_file(offset: u64, size: usize) -> Self {
        Self {
            item_id: 0,
            offset,
            size,
            spatial_id: AVIF_SPATIAL_ID_UNSET as u8,
            is_sync: false,
            data: Bytes::default(),
            is_partial: false,
        }
    }

    pub fn in_item(item_id: u32, sample: &ItemSample) -> Self {
        Self {
            item_id,
            spatial_id: sample.spatial_id,
            is_sync: sample.is_sync,
            ..Self::in_file(sample.offset as u64, sample.size)
        }
    }

    pub fn has_all_data(&self) -> bool {
        self.data.as_slice().len() >= self.size
    }

    /// Reads the data, or at least `limit` bytes of it if this is not zero. `meta` has the
    /// item of the sample.
    pub fn read(
        &mut self,
        meta: &mut Meta<'io>,
        input: &mut Input<'io>,
        limit: usize,
        diag: &mut Diagnostics,
    ) -> Result<(), avifResult> {
        if !self.data.as_slice().is_empty() && !self.is_partial {
            return Ok(());
        }
        let size = match limit {
            0 => self.size,
            limit => self.size.min(limit),
        };
        if self.item_id != 0 {
            let item = meta.find_or_create(self.item_id)?;
            let offset = usize::try_from(self.offset).map_err(|_| AVIF_RESULT_BMFF_PARSE_FAILED)?;
            self.data = meta.read_item(item, input, offset, size, diag)?;
            self.is_partial = meta.items[item].is_data_partial;
            return Ok(());
        }

        let size_hint = input.size_hint();
        if size_hint > 0 && self.offset > size_hint {
            return Err(AVIF_RESULT_BMFF_PARSE_FAILED);
        }
        let bytes = input.read_bytes(self.offset, size)?;
        if bytes.as_slice().len() != size {
            return Err(AVIF_RESULT_TRUNCATED_DATA);
        }
        self.data = bytes;
        self.is_partial = size != self.size;
        Ok(())
    }
}

impl<'io> Meta<'io> {
    /// Reads `limit` bytes of an item from `offset`, or all if this is zero or too much. If
    /// the whole item was read before, the result has all bytes from `offset`.
    pub fn read_item(
        &mut self,
        item: usize,
        input: &mut Input<'io>,
        offset: usize,
        limit: usize,
        diag: &mut Diagnostics,
    ) -> Result<Bytes<'io>, avifResult> {
        let Self {
            items, item_data, ..
        } = self;
        let item = &mut items[item];
        let id = item.id;
        let mut fail = |result: avifResult, message: fmt::Arguments| {
            diag.report(message);
            Err(result)
        };
        let size_hint = input.size_hint();

        if let Some(data) = item.data.as_ref().filter(|_| !item.is_data_partial) {
            let size = data.as_slice().len().saturating_sub(offset);
            return match data.part(offset, size) {
                Some(bytes) if size != 0 => Ok(bytes),
                _ => fail(
                    AVIF_RESULT_TRUNCATED_DATA,
                    format_args!("Item ID {id} read has overflowing offset"),
                ),
            };
        }
        if item.extents.is_empty() {
            return fail(
                AVIF_RESULT_TRUNCATED_DATA,
                format_args!("Item ID {id} has zero extents"),
            );
        }
        if item.is_in_item_data && item_data.as_slice().is_empty() {
            return fail(
                AVIF_RESULT_NO_CONTENT,
                format_args!(
                    "Item ID {id} is stored in an idat, but no associated idat box was found"
                ),
            );
        }
        if size_hint > 0 && item.size as u64 > size_hint {
            return fail(
                AVIF_RESULT_TRUNCATED_DATA,
                format_args!(
                    "Item ID {id} reported size failed size hint sanity check. Truncated data?"
                ),
            );
        }
        if offset >= item.size {
            return fail(
                AVIF_RESULT_TRUNCATED_DATA,
                format_args!("Item ID {id} read has overflowing offset"),
            );
        }
        let size = match limit {
            0 => item.size - offset,
            limit => limit.min(item.size - offset),
        };
        let end = offset + size;

        // Other parts of the item can still be in use, so new data never replaces them.
        let mut data = Bytes::default();
        let mut copy = Vec::new();
        let is_copied = item.extents.len() != 1;
        let mut remaining = end;
        for extent in &item.extents {
            let size = extent.size.min(remaining);
            let bytes = if item.is_in_item_data {
                let all = item_data.as_slice().len();
                let start = usize::try_from(extent.offset).ok();
                let Some(start) = start.filter(|start| *start <= all) else {
                    return fail(
                        AVIF_RESULT_BMFF_PARSE_FAILED,
                        format_args!("Item ID {id} has impossible extent offset in idat buffer"),
                    );
                };
                let part = item_data.part(start, size);
                let Some(bytes) = part.filter(|_| extent.size <= all - start) else {
                    return fail(
                        AVIF_RESULT_BMFF_PARSE_FAILED,
                        format_args!("Item ID {id} has impossible extent size in idat buffer"),
                    );
                };
                bytes
            } else {
                if size_hint > 0 && extent.offset > size_hint {
                    return fail(
                        AVIF_RESULT_BMFF_PARSE_FAILED,
                        format_args!(
                            "Item ID {id} extent offset failed size hint sanity check. Truncated \
                             data?"
                        ),
                    );
                }
                let bytes = input.read_bytes(extent.offset, size)?;
                let len = bytes.as_slice().len();
                if len != size {
                    return fail(
                        AVIF_RESULT_TRUNCATED_DATA,
                        format_args!(
                            "Item ID {id} tried to read {size} bytes, but only received {len} bytes"
                        ),
                    );
                }
                bytes
            };
            if is_copied {
                // Only the data shows whether the size of the item is true.
                copy.try_reserve(size)
                    .map_err(|_| AVIF_RESULT_OUT_OF_MEMORY)?;
                copy.extend_from_slice(bytes.as_slice());
            } else {
                data = bytes;
            }
            remaining -= size;
            if remaining == 0 {
                break;
            }
        }
        if remaining != 0 {
            return fail(
                AVIF_RESULT_TRUNCATED_DATA,
                format_args!("Item ID {id} has {remaining} unexpected trailing bytes"),
            );
        }
        if is_copied {
            data = copy.into();
        }
        item.is_data_partial = item.size != end;
        let part = data.part(offset, size);
        item.data = Some(data);
        part.ok_or(AVIF_RESULT_INTERNAL_ERROR)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::Cell;

    use super::*;
    use crate::items::Item;

    static FILE: [u8; 6] = *b"012345";

    /// A file that has data only up to an offset, which can change.
    pub struct GrowingFile<'a> {
        pub file: &'a [u8],
        pub end: &'a Cell<u64>,
    }

    impl IoSource for GrowingFile<'_> {
        fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> io::Result<IoReadStatus> {
            if offset + buf.len() as u64 > self.end.get() {
                return Ok(IoReadStatus::WaitingOnIo);
            }
            self.file.read_at(offset, buf)
        }
    }

    /// The data of `FILE`, borrowed or from a source.
    fn inputs() -> [Input<'static>; 2] {
        [Input::Memory(&FILE), Input::from_source(&FILE[..])]
    }

    fn read<'io>(
        sample: &mut Sample<'io>,
        meta: &mut Meta<'io>,
        input: &mut Input<'io>,
        limit: usize,
    ) -> Result<(), avifResult> {
        sample.read(meta, input, limit, &mut Diagnostics::default())
    }

    fn meta_with_item(extents: &[Extent]) -> Meta<'static> {
        let mut item = Item::new(1);
        item.size = extents.iter().map(|extent| extent.size).sum();
        item.extents = extents.to_vec();
        let mut meta = Meta::default();
        meta.items.push(item);
        meta
    }

    fn sample_of_item(offset: u64, size: usize) -> Sample<'static> {
        Sample {
            item_id: 1,
            ..Sample::in_file(offset, size)
        }
    }

    /// A file can say that its items are huge, and a source does not have to know its size.
    #[test]
    fn memory_is_only_for_data_that_the_source_has() {
        const HUGE: usize = usize::MAX / 4;
        let end = Cell::new(u64::MAX);
        for extents in [
            &[Extent {
                offset: 1,
                size: HUGE,
            }][..],
            &[
                Extent { offset: 1, size: 3 },
                Extent {
                    offset: 2,
                    size: HUGE,
                },
            ],
        ] {
            let mut meta = meta_with_item(extents);
            let mut input = Input::from_source(GrowingFile {
                file: &FILE,
                end: &end,
            });
            let mut sample = sample_of_item(0, meta.items[0].size);
            assert_eq!(read(&mut sample, &mut meta, &mut input, 4), Ok(()));
            assert_eq!(sample.data.as_slice().len(), 4);
            let result = read(&mut sample, &mut meta, &mut input, 0);
            assert_eq!(result, Err(AVIF_RESULT_TRUNCATED_DATA));
        }
    }

    #[test]
    fn samples_share_the_bytes_of_their_item() {
        for (mut input, is_borrowed) in inputs().into_iter().zip([true, false]) {
            let mut meta = meta_with_item(&[Extent { offset: 1, size: 4 }]);
            let mut sample = |offset| {
                let mut sample = sample_of_item(offset, 2);
                assert_eq!(read(&mut sample, &mut meta, &mut input, 0), Ok(()));
                sample
            };
            // The first call does not read the whole item, but the second one does.
            let samples = [sample(0), sample(2), sample(0)];
            let bytes = samples.each_ref().map(|sample| sample.data.as_slice());
            // If the item is complete, a sample has all of the rest.
            assert_eq!(bytes, [&b"12"[..], b"34", b"1234"]);
            assert_eq!(bytes[1].as_ptr(), bytes[2][2..].as_ptr());
            assert_eq!(bytes[0].as_ptr() == &raw const FILE[1], is_borrowed);
        }
    }

    #[test]
    fn an_item_can_have_several_parts() {
        for mut input in inputs() {
            let extents = [(4, 2), (0, 1), (2, 1)];
            let extents = extents.map(|(offset, size)| Extent { offset, size });
            let mut meta = meta_with_item(&extents);
            let mut diag = Diagnostics::default();
            let mut read = |offset, limit| {
                let bytes = meta.read_item(0, &mut input, offset, limit, &mut diag);
                bytes.map(|bytes| bytes.as_slice().to_vec())
            };
            assert_eq!(read(1, 2), Ok(b"50".to_vec()));
            assert_eq!(read(0, 0), Ok(b"4502".to_vec()));
            assert_eq!(read(4, 0), Err(AVIF_RESULT_TRUNCATED_DATA));
            let message = "Item ID 1 read has overflowing offset";
            assert_eq!(diag.message().unwrap(), message);
        }
    }

    #[test]
    fn a_sample_of_a_track_is_a_copy_unless_the_file_is_in_memory() {
        for (mut input, is_borrowed) in inputs().into_iter().zip([true, false]) {
            let mut sample = Sample::in_file(2, 3);
            let mut read = |limit| {
                read(&mut sample, &mut Meta::default(), &mut input, limit).unwrap();
                let bytes = sample.data.as_slice();
                (bytes.to_vec(), sample.has_all_data(), bytes.as_ptr())
            };
            let (bytes, is_complete, _) = read(1);
            assert_eq!((&bytes[..], is_complete), (&b"2"[..], false));
            let (bytes, is_complete, address) = read(0);
            assert_eq!((&bytes[..], is_complete), (&b"234"[..], true));
            assert_eq!(address == &raw const FILE[2], is_borrowed);
            // There is nothing left to read.
            assert_eq!(read(1).2, address);
        }
    }

    #[test]
    fn a_sample_beyond_the_end_of_the_file_is_truncated() {
        for mut input in inputs() {
            let mut sample = Sample::in_file(4, 3);
            let result = read(&mut sample, &mut Meta::default(), &mut input, 0);
            assert_eq!(result, Err(AVIF_RESULT_TRUNCATED_DATA));
        }
    }

    #[test]
    fn a_source_can_return_less_than_the_decoder_has_asked_for() {
        /// Returns one byte with each call.
        struct Slow;

        impl IoSource for Slow {
            fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> io::Result<IoReadStatus> {
                let size = buf.len().min(1);
                (&FILE[..]).read_at(offset, &mut buf[..size])
            }
        }

        let mut input = Input::from_source(Slow);
        assert_eq!(input.size_hint(), 0);
        assert_eq!(input.read(1, 3), Ok(&b"123"[..]));
        assert_eq!(input.read(4, usize::MAX), Ok(&b"45"[..]));
        assert_eq!(input.read(6, 1), Ok(&b""[..]));
        assert_eq!(input.take_error(), None);
        assert_eq!(input.read(7, 0), Err(AVIF_RESULT_IO_ERROR));
        let error = Some("read offset exceeds slice length".into());
        assert_eq!(input.take_error(), error);
        assert_eq!(input.take_error(), None);
        // The end of the file, but not the position after it, is valid.
        assert_eq!(Input::Memory(&FILE).read(6, 1), Ok(&b""[..]));
        assert_eq!(Input::Memory(&FILE).read(7, 0), Err(AVIF_RESULT_IO_ERROR));
    }

    #[test]
    fn a_layer_keeps_its_bytes_while_the_next_one_waits() {
        // The first extent has the first layer.
        let mut meta =
            meta_with_item(&[Extent { offset: 1, size: 2 }, Extent { offset: 3, size: 2 }]);
        let end = Cell::new(3);
        let mut input = Input::from_source(GrowingFile {
            file: &FILE,
            end: &end,
        });
        let [mut first, mut second] = [0, 2].map(|offset| sample_of_item(offset, 2));
        assert_eq!(read(&mut first, &mut meta, &mut input, 0), Ok(()));
        for _ in 0..2 {
            let result = read(&mut second, &mut meta, &mut input, 0);
            assert_eq!(result, Err(AVIF_RESULT_WAITING_ON_IO));
            assert_eq!(first.data.as_slice(), b"12");
        }
        end.set(5);
        assert_eq!(read(&mut second, &mut meta, &mut input, 0), Ok(()));
        let [first, second] = [&first, &second].map(|sample| sample.data.as_slice());
        assert_eq!((first, second), (&b"12"[..], &b"34"[..]));
    }
}
