// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/read.c.

//! How the decoder gets the coded data of a file.
//!
//! The memory comes from the reader of the caller, which can keep it or replace it with
//! each call. So a sample either has a pointer to memory that stays, or a copy.

#![warn(nonstandard_style, unused, unsafe_op_in_unsafe_fn, clippy::all)]

use core::{fmt, ptr};

use crate::c_api::{avifDiagnosticsClearError, check, diagnostics};
use crate::diag::Diagnostics;
use crate::items::{ItemSample, Meta};
use crate::rawdata::slice_from_raw;
use crate::types::*;
use crate::utils::vec_with_capacity;

/// The diagnostics of a decoder. Codecs and readers of the caller can write to them too, so
/// there is no reference to them while such a function runs.
pub(crate) struct SharedDiagnostics(*mut avifDiagnostics);

impl SharedDiagnostics {
    /// # Safety
    ///
    /// `diag` must not be null, and be valid as long as the result. Its buffer must start with
    /// a value.
    pub unsafe fn new(diag: *mut avifDiagnostics) -> Self {
        Self(diag)
    }

    pub fn as_ptr(&mut self) -> *mut avifDiagnostics {
        self.0
    }

    pub fn get(&mut self) -> Diagnostics<'_> {
        // SAFETY: `new` guarantees it.
        unsafe { diagnostics(self.0) }
    }

    pub fn report(&mut self, message: impl fmt::Display) {
        self.get().report(message);
    }

    pub fn clear(&mut self) {
        // SAFETY: `new` guarantees it.
        unsafe { avifDiagnosticsClearError(self.0) };
    }
}

/// The reader of a decoder.
pub(crate) struct Input(*mut avifIO);

impl Input {
    /// # Safety
    ///
    /// Unless `io` is null, it must be valid as long as the result, and its functions must
    /// keep the contract of `avifIOReadFunc`.
    pub unsafe fn new(io: *mut avifIO) -> Self {
        Self(io)
    }

    /// The size of the file, or zero if it is not known.
    pub fn size_hint(&self) -> u64 {
        // SAFETY: `new` guarantees it. The reader can change the value.
        unsafe { self.0.as_ref() }.map_or(0, |io| io.sizeHint)
    }

    /// Whether the memory of the results stays valid.
    fn is_persistent(&self) -> bool {
        // SAFETY: as for `size_hint`.
        unsafe { self.0.as_ref() }.is_some_and(|io| io.persistent != 0)
    }

    pub fn can_read(&self) -> bool {
        // SAFETY: as for `size_hint`.
        unsafe { self.0.as_ref() }.is_some_and(|io| io.read.is_some())
    }

    /// Reads bytes from the file. At its end, the result has fewer than `size`.
    pub fn read(&mut self, offset: u64, size: usize) -> Result<&[u8], avifResult> {
        // SAFETY: as for `size_hint`.
        let read = unsafe { self.0.as_ref() }
            .and_then(|io| io.read)
            .ok_or(AVIF_RESULT_IO_NOT_SET)?;
        let mut out = avifROData {
            data: ptr::null(),
            size: 0,
        };
        // SAFETY: `new` guarantees that the reader keeps the contract. So the bytes have
        // values, and they are valid until the next call.
        unsafe {
            check(read(self.0, 0, offset, size, &mut out))?;
            Ok(slice_from_raw(out.data, out.size))
        }
    }
}

/// The part of the coded data that was read.
pub(crate) enum Bytes {
    None,
    /// Memory that does not belong to the value
    Borrowed(BorrowedBytes),
    Owned(Vec<u8>),
}

pub(crate) struct BorrowedBytes(*const [u8]);

impl Bytes {
    /// # Safety
    ///
    /// The bytes must stay valid and keep their values as long as something uses the result.
    unsafe fn borrowed(bytes: &[u8]) -> Self {
        Self::Borrowed(BorrowedBytes(bytes))
    }

    /// A part of the bytes.
    ///
    /// # Safety
    ///
    /// The bytes must stay where they are as long as something uses the result, even if
    /// `self` gets more or writes the same values again.
    unsafe fn part(&self, offset: usize, size: usize) -> Self {
        let bytes = &self.as_slice()[offset..][..size];
        let start = match self {
            // Not from the slice, because a change of the vector ends its borrow.
            Self::Owned(all) => all.as_ptr().wrapping_add(offset),
            _ => bytes.as_ptr(),
        };
        Self::Borrowed(BorrowedBytes(ptr::slice_from_raw_parts(start, size)))
    }

    pub fn as_slice(&self) -> &[u8] {
        match self {
            Self::None => &[],
            // SAFETY: `borrowed` or `part` guarantees it.
            Self::Borrowed(BorrowedBytes(bytes)) => unsafe { &**bytes },
            Self::Owned(bytes) => bytes,
        }
    }
}

/// The coded data of one image, or of one layer of it.
pub(crate) struct Sample {
    /// The item with the data, or zero for a sample of a track
    pub item_id: u32,
    /// The position in the item or in the file
    pub offset: u64,
    pub size: usize,
    /// The layer to show, or [`AVIF_SPATIAL_ID_UNSET`]
    pub spatial_id: u8,
    /// Whether the decoder can start with this sample
    pub is_sync: bool,
    pub data: Bytes,
    /// Whether `data` or the item has not all bytes yet
    is_partial: bool,
}

impl Sample {
    pub fn in_file(offset: u64, size: usize) -> Self {
        Self {
            item_id: 0,
            offset,
            size,
            spatial_id: AVIF_SPATIAL_ID_UNSET as u8,
            is_sync: false,
            data: Bytes::None,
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
    ///
    /// # Safety
    ///
    /// The data can be a part of that of the item. So `meta` must stay as long as something
    /// uses `data`, and only [`Meta::read_item`] may change the data of the item.
    pub unsafe fn read(
        &mut self,
        meta: &mut Meta,
        input: &mut Input,
        limit: usize,
        diag: &mut SharedDiagnostics,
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
            let size = meta.read_item(item, input, offset, size, diag)?.len();
            let item = &meta.items[item];
            // SAFETY: `read_item` keeps the bytes of an item where they are, and the caller
            // guarantees the rest.
            self.data = unsafe { item.data.part(offset, size) };
            self.is_partial = item.is_data_partial;
            return Ok(());
        }

        let size_hint = input.size_hint();
        if size_hint > 0 && self.offset > size_hint {
            return Err(AVIF_RESULT_BMFF_PARSE_FAILED);
        }
        let is_persistent = input.is_persistent();
        let bytes = input.read(self.offset, size)?;
        if bytes.len() != size {
            return Err(AVIF_RESULT_TRUNCATED_DATA);
        }
        self.data = if is_persistent {
            // SAFETY: the reader says that the memory stays valid.
            unsafe { Bytes::borrowed(bytes) }
        } else {
            let mut copy = vec_with_capacity(size)?;
            copy.extend_from_slice(bytes);
            Bytes::Owned(copy)
        };
        self.is_partial = size != self.size;
        Ok(())
    }
}

impl Meta {
    /// Reads `limit` bytes of an item from `offset`, or all if this is zero or too much. If
    /// the whole item was read before, the result has all bytes from `offset`. The bytes
    /// stay where they are as long as the item and the memory of a persistent reader.
    pub fn read_item(
        &mut self,
        item: usize,
        input: &mut Input,
        offset: usize,
        limit: usize,
        diag: &mut SharedDiagnostics,
    ) -> Result<&[u8], avifResult> {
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

        if !matches!(item.data, Bytes::None) && !item.is_data_partial {
            return match item.data.as_slice().get(offset..) {
                None | Some([]) => fail(
                    AVIF_RESULT_TRUNCATED_DATA,
                    format_args!("Item ID {id} read has overflowing offset"),
                ),
                Some(bytes) => Ok(bytes),
            };
        }
        if item.extents.is_empty() {
            return fail(
                AVIF_RESULT_TRUNCATED_DATA,
                format_args!("Item ID {id} has zero extents"),
            );
        }
        if item.is_in_item_data && item_data.is_empty() {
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

        // The AV1 decoder can still use bytes of an earlier sample, so an owned buffer stays,
        // even if the caller has changed to a reader with persistent memory.
        let is_owned = matches!(item.data, Bytes::Owned(_));
        let is_borrowed =
            !is_owned && item.extents.len() == 1 && (item.is_in_item_data || input.is_persistent());
        if !is_borrowed && !is_owned {
            item.data = Bytes::Owned(vec_with_capacity(item.size)?);
        }
        item.is_data_partial = true;
        if let Bytes::Owned(bytes) = &mut item.data {
            // Samples can have pointers to the bytes, so they have to stay where they are.
            // The capacity is sufficient for the whole item.
            bytes.clear();
        }
        let mut remaining = end;
        for extent in &item.extents {
            let size = extent.size.min(remaining);
            let bytes = if item.is_in_item_data {
                let Some(bytes) = usize::try_from(extent.offset)
                    .ok()
                    .and_then(|offset| item_data.get(offset..))
                else {
                    return fail(
                        AVIF_RESULT_BMFF_PARSE_FAILED,
                        format_args!("Item ID {id} has impossible extent offset in idat buffer"),
                    );
                };
                if extent.size > bytes.len() {
                    return fail(
                        AVIF_RESULT_BMFF_PARSE_FAILED,
                        format_args!("Item ID {id} has impossible extent size in idat buffer"),
                    );
                }
                &bytes[..size]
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
                let bytes = input.read(extent.offset, size)?;
                if bytes.len() != size {
                    return fail(
                        AVIF_RESULT_TRUNCATED_DATA,
                        format_args!(
                            "Item ID {id} tried to read {size} bytes, but only received {} bytes",
                            bytes.len()
                        ),
                    );
                }
                bytes
            };
            match &mut item.data {
                Bytes::Owned(owned) => owned.extend_from_slice(bytes),
                // SAFETY: nothing changes the content of the `idat` box after the parser, and
                // it belongs to the same metadata as the item. The other memory belongs to a
                // persistent reader.
                borrowed => *borrowed = unsafe { Bytes::borrowed(bytes) },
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
        item.is_data_partial = item.size != end;
        Ok(&item.data.as_slice()[offset..][..size])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::Item;

    static FILE: [u8; 6] = *b"012345";

    /// Gives a part of `FILE`.
    unsafe extern "C" fn read_file(
        _: *mut avifIO,
        _: u32,
        offset: u64,
        size: usize,
        out: *mut avifROData,
    ) -> avifResult {
        let bytes = &FILE[(offset as usize).min(FILE.len())..];
        let bytes = &bytes[..size.min(bytes.len())];
        // SAFETY: the pointer comes from `Input::read`.
        unsafe {
            *out = avifROData {
                data: bytes.as_ptr(),
                size: bytes.len(),
            };
        }
        AVIF_RESULT_OK
    }

    fn io(persistent: avifBool) -> avifIO {
        avifIO {
            destroy: None,
            read: Some(read_file),
            write: None,
            sizeHint: 0,
            persistent,
            data: ptr::null_mut(),
        }
    }

    fn no_message() -> avifDiagnostics {
        // SAFETY: zeros are an empty message.
        unsafe { core::mem::zeroed() }
    }

    fn read(
        sample: &mut Sample,
        meta: &mut Meta,
        io: &mut avifIO,
        limit: usize,
    ) -> Result<(), avifResult> {
        let mut diag = no_message();
        // SAFETY: the reader and the diagnostics are valid until the end of the function. The
        // tests keep the metadata longer than the sample.
        unsafe {
            let diag = &mut SharedDiagnostics::new(&mut diag);
            sample.read(meta, &mut Input::new(io), limit, diag)
        }
    }

    #[test]
    fn bytes_of_an_item_stay_where_they_are_after_a_change_of_the_reader() {
        let mut item = Item::new(1);
        item.size = 4;
        item.extents.push(avifExtent { offset: 1, size: 4 });
        let mut meta = Meta::default();
        meta.items.push(item);
        let mut sample = |persistent, offset| {
            let mut sample = Sample::in_file(offset, 2);
            sample.item_id = 1;
            let result = read(&mut sample, &mut meta, &mut io(persistent), 0);
            assert_eq!(result, Ok(()));
            sample
        };
        let first = sample(AVIF_FALSE, 0);
        let second = sample(AVIF_TRUE, 2);
        // The second call did not free the bytes of the first one.
        let [first, second] = [&first, &second].map(|sample| sample.data.as_slice());
        assert_eq!((first, second), (&b"12"[..], &b"34"[..]));
        assert_eq!(second.as_ptr(), first.as_ptr().wrapping_add(2));
        assert_ne!(first.as_ptr(), &raw const FILE[1]);
    }

    #[test]
    fn a_sample_of_a_track_is_a_copy_unless_the_reader_keeps_its_memory() {
        for persistent in [AVIF_FALSE, AVIF_TRUE] {
            let mut io = io(persistent);
            let mut sample = Sample::in_file(2, 3);
            let mut read = |limit| {
                read(&mut sample, &mut Meta::default(), &mut io, limit).unwrap();
                let bytes = sample.data.as_slice();
                (bytes.to_vec(), sample.has_all_data(), bytes.as_ptr())
            };
            let (bytes, is_complete, _) = read(1);
            assert_eq!((&bytes[..], is_complete), (&b"2"[..], false));
            let (bytes, is_complete, address) = read(0);
            assert_eq!((&bytes[..], is_complete), (&b"234"[..], true));
            assert_eq!(address == &raw const FILE[2], persistent == AVIF_TRUE);
            // There is nothing left to read.
            assert_eq!(read(1).2, address);
        }
    }

    #[test]
    fn a_sample_beyond_the_end_of_the_file_is_truncated() {
        let mut sample = Sample::in_file(4, 3);
        let result = read(&mut sample, &mut Meta::default(), &mut io(AVIF_TRUE), 0);
        assert_eq!(result, Err(AVIF_RESULT_TRUNCATED_DATA));
    }

    #[test]
    fn there_is_an_error_without_a_reader() {
        // SAFETY: null stands for no reader.
        let mut input = unsafe { Input::new(ptr::null_mut()) };
        assert!(!input.can_read());
        assert_eq!(input.size_hint(), 0);
        assert_eq!(input.read(0, 1), Err(AVIF_RESULT_IO_NOT_SET));
    }

    /// Like `read_file`, but the memory only has values until the next call, and there is
    /// nothing after the offset that `data` points to.
    unsafe extern "C" fn read_available(
        io: *mut avifIO,
        _: u32,
        offset: u64,
        size: usize,
        out: *mut avifROData,
    ) -> avifResult {
        // SAFETY: the test keeps the end valid. The other pointers come from `Input::read`.
        unsafe {
            if offset + size as u64 > *(*io).data.cast::<u64>() {
                return AVIF_RESULT_WAITING_ON_IO;
            }
            read_file(io, 0, offset, size, out)
        }
    }

    #[test]
    fn a_layer_keeps_its_bytes_while_the_next_one_waits() {
        let mut item = Item::new(1);
        item.size = 4;
        // The first extent has the first layer.
        item.extents.push(avifExtent { offset: 1, size: 2 });
        item.extents.push(avifExtent { offset: 3, size: 2 });
        let mut meta = Meta::default();
        meta.items.push(item);
        let mut end = 3_u64;
        let end = &raw mut end;
        let mut io = avifIO {
            read: Some(read_available),
            data: end.cast(),
            ..io(AVIF_FALSE)
        };
        let [mut first, mut second] = [0, 2].map(|offset| {
            let mut sample = Sample::in_file(offset, 2);
            sample.item_id = 1;
            sample
        });
        assert_eq!(read(&mut first, &mut meta, &mut io, 0), Ok(()));
        for _ in 0..2 {
            let result = read(&mut second, &mut meta, &mut io, 0);
            assert_eq!(result, Err(AVIF_RESULT_WAITING_ON_IO));
            assert_eq!(first.data.as_slice(), b"12");
        }
        // SAFETY: there is no reference to the value.
        unsafe { *end = 5 };
        assert_eq!(read(&mut second, &mut meta, &mut io, 0), Ok(()));
        let [first, second] = [&first, &second].map(|sample| sample.data.as_slice());
        assert_eq!((first, second), (&b"12"[..], &b"34"[..]));
    }
}
