// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Planar storage from `lib/jxl/image.{h,cc}`. Planes own initialized aligned
//! memory from their memory manager; sealed numeric samples allow safe typed
//! views of those bytes. Rows expose physical padding, while `xsize` remains
//! the valid sample count. Upstream's MSan-only padding poison annotations
//! (`msan::PoisonMemory` / `msan::UnpoisonMemory`) are C++-sanitizer-only
//! stubs and are not applicable in safe zero-initialized Rust storage.

use super::base::status::{Status, StatusCode, StatusOr};
use super::memory_manager_internal::{AlignedMemory, MemoryManagerPtr, bytes_per_row};
use std::marker::PhantomData;
use std::mem::{align_of, size_of, swap};

mod sealed {
    pub trait Sample {}
    impl Sample for u8 {}
    impl Sample for i8 {}
    impl Sample for u16 {}
    impl Sample for i16 {}
    impl Sample for u32 {}
    impl Sample for i32 {}
    impl Sample for u64 {}
    impl Sample for i64 {}
    impl Sample for f32 {}
    impl Sample for f64 {}
}
/// Source POD numeric sample instantiations. All bit patterns are valid,
/// alignment is at most eight, and every sample occupies 1, 2, 4, or 8 bytes.
pub trait Sample: sealed::Sample + Copy + Default {}
impl Sample for u8 {}
impl Sample for i8 {}
impl Sample for u16 {}
impl Sample for i16 {}
impl Sample for u32 {}
impl Sample for i32 {}
impl Sample for u64 {}
impl Sample for i64 {}
impl Sample for f32 {}
impl Sample for f64 {}

#[derive(Default)]
struct PlaneBase {
    xsize: u32,
    ysize: u32,
    orig_xsize: u32,
    orig_ysize: u32,
    bytes_per_row: usize,
    bytes: Option<AlignedMemory>,
    sizeof_t: usize,
}
impl PlaneBase {
    fn new(xsize: u32, ysize: u32, sizeof_t: usize) -> Self {
        Self {
            xsize,
            ysize,
            orig_xsize: xsize,
            orig_ysize: ysize,
            sizeof_t,
            ..Self::default()
        }
    }
    fn allocate(&mut self, pre_padding: usize, memory_manager: MemoryManagerPtr) -> Status {
        if self.bytes.is_some() || self.bytes_per_row != 0 {
            return Err(StatusCode::GenericError);
        }
        self.bytes_per_row = bytes_per_row(self.xsize as usize, self.sizeof_t)?;
        if self.xsize == 0 || self.ysize == 0 {
            return Ok(());
        }
        let total = (self.ysize as usize)
            .checked_mul(self.bytes_per_row)
            .ok_or(StatusCode::GenericError)?;
        // A null source memory manager fails only when allocation is reached.
        // This preserves reallocating a channel whose previous plane was empty.
        self.bytes = Some(AlignedMemory::create(
            memory_manager,
            total,
            pre_padding.wrapping_mul(self.sizeof_t),
        )?);
        Ok(())
    }
    fn shrink_to(&mut self, xsize: usize, ysize: usize) -> Status {
        if xsize > self.orig_xsize as usize || ysize > self.orig_ysize as usize {
            return Err(StatusCode::GenericError);
        }
        self.xsize = xsize as u32;
        self.ysize = ysize as u32;
        Ok(())
    }
    fn swap(&mut self, other: &mut Self) {
        swap(&mut self.xsize, &mut other.xsize);
        swap(&mut self.ysize, &mut other.ysize);
        swap(&mut self.orig_xsize, &mut other.orig_xsize);
        swap(&mut self.orig_ysize, &mut other.orig_ysize);
        swap(&mut self.bytes_per_row, &mut other.bytes_per_row);
        swap(&mut self.bytes, &mut other.bytes);
        // The source does not swap sizeof_t.
    }
}
pub struct Plane<T: Sample> {
    base: PlaneBase,
    sample: PhantomData<T>,
}
impl<T: Sample> Default for Plane<T> {
    fn default() -> Self {
        Self {
            base: PlaneBase::default(),
            sample: PhantomData,
        }
    }
}
impl<T: Sample> Plane<T> {
    pub const NUM_PLANES: usize = 1;
    /// Plane::Create through the native allocator boundary.
    pub fn create(xsize: usize, ysize: usize) -> StatusOr<Self> {
        Self::create_in(xsize, ysize, 0, MemoryManagerPtr::NATIVE)
    }
    pub fn create_with_pre_padding(
        xsize: usize,
        ysize: usize,
        pre_padding: usize,
    ) -> StatusOr<Self> {
        Self::create_in(xsize, ysize, pre_padding, MemoryManagerPtr::NATIVE)
    }
    /// The source Plane::Create(memory_manager, xsize, ysize, pre_padding).
    pub fn create_in(
        xsize: usize,
        ysize: usize,
        pre_padding: usize,
        memory_manager: MemoryManagerPtr,
    ) -> StatusOr<Self> {
        let x = xsize as u32;
        let y = ysize as u32;
        if x as usize != xsize || y as usize != ysize {
            return Err(StatusCode::GenericError);
        }
        let mut value = Self {
            base: PlaneBase::new(x, y, size_of::<T>()),
            sample: PhantomData,
        };
        value.base.allocate(pre_padding, memory_manager)?;
        Ok(value)
    }
    pub fn xsize(&self) -> usize {
        self.base.xsize as usize
    }
    pub fn ysize(&self) -> usize {
        self.base.ysize as usize
    }
    pub fn bytes_per_row(&self) -> usize {
        self.base.bytes_per_row
    }
    pub fn pixels_per_row(&self) -> isize {
        (self.bytes_per_row() / size_of::<T>()) as isize
    }
    pub fn bytes(&self) -> Option<&[u8]> {
        self.base.bytes.as_ref().map(AlignedMemory::bytes)
    }
    pub fn bytes_mut(&mut self) -> Option<&mut [u8]> {
        self.base.bytes.as_mut().map(AlignedMemory::bytes_mut)
    }
    /// Complete initialized sample storage, including physical row padding.
    /// Used to represent source pointers with relative row/sample offsets.
    pub fn pixels(&self) -> Option<&[T]> {
        self.base
            .bytes
            .as_ref()
            .map(|memory| self.row_at(0, memory.bytes().len()))
    }
    /// Complete initialized sample storage under an exclusive owner borrow.
    pub fn pixels_mut(&mut self) -> Option<&mut [T]> {
        let length = self.base.bytes.as_ref()?.bytes().len();
        Some(self.row_at_mut(0, length))
    }
    /// The source memory_manager(): that of the allocation, or null.
    pub fn memory_manager(&self) -> MemoryManagerPtr {
        self.base
            .bytes
            .as_ref()
            .map_or(MemoryManagerPtr::NULL, AlignedMemory::memory_manager)
    }
    #[inline(always)]
    fn row_at(&self, offset: usize, length: usize) -> &[T] {
        let Some(memory) = self.base.bytes.as_ref() else {
            assert_eq!(length, 0);
            return &[];
        };
        assert_eq!(offset % align_of::<T>(), 0);
        assert_eq!(length % size_of::<T>(), 0);
        let end = offset.checked_add(length).expect("row extent overflow");
        let bytes = &memory.bytes()[offset..end];
        // SAFETY: AlignedMemory owns initialized storage aligned to 128 bytes.
        // The checked slice bounds and aligned offset cover whole sealed Sample
        // elements, whose alignments are <=8 and whose bit patterns are all
        // valid. Its shared owner borrow keeps storage live and prevents mutation.
        unsafe { std::slice::from_raw_parts(bytes.as_ptr().cast::<T>(), length / size_of::<T>()) }
    }
    #[inline(always)]
    fn row_at_mut(&mut self, offset: usize, length: usize) -> &mut [T] {
        let Some(memory) = self.base.bytes.as_mut() else {
            assert_eq!(length, 0);
            return &mut [];
        };
        assert_eq!(offset % align_of::<T>(), 0);
        assert_eq!(length % size_of::<T>(), 0);
        let end = offset.checked_add(length).expect("row extent overflow");
        let bytes = &mut memory.bytes_mut()[offset..end];
        // SAFETY: Same allocation, initialization, sample-validity, alignment,
        // and checked-extent proof as row_at. The exclusive owner borrow rules
        // out other byte or typed views for the returned slice's lifetime.
        unsafe {
            std::slice::from_raw_parts_mut(bytes.as_mut_ptr().cast::<T>(), length / size_of::<T>())
        }
    }
    #[inline(always)]
    pub fn row(&self, y: usize) -> &[T] {
        assert!(y < self.ysize());
        self.row_at(y.wrapping_mul(self.bytes_per_row()), self.bytes_per_row())
    }
    #[inline(always)]
    pub fn row_mut(&mut self, y: usize) -> &mut [T] {
        assert!(y < self.ysize());
        self.row_at_mut(y.wrapping_mul(self.bytes_per_row()), self.bytes_per_row())
    }
    /// `count` rows from `begin` on, `stride` bytes apart, as disjoint
    /// exclusive borrows.
    fn split_rows_at_mut(&mut self, begin: usize, count: usize, stride: usize) -> Vec<&mut [T]> {
        if stride == 0 {
            return (0..count).map(|_| <&mut [T]>::default()).collect();
        }
        self.row_at_mut(begin * stride, count * stride)
            .chunks_exact_mut(stride / size_of::<T>())
            .collect()
    }
    /// The rows `begin..end` as disjoint exclusive borrows, each as `row_mut`
    /// returns it: one part per row task of `run_on_pool_parts`.
    pub(crate) fn split_rows_mut(&mut self, begin: usize, end: usize) -> Vec<&mut [T]> {
        assert!(begin <= end && end <= self.ysize());
        self.split_rows_at_mut(begin, end - begin, self.bytes_per_row())
    }
    /// The plane cut into a grid of disjoint windows in row-major order.
    /// `x_cuts` and `y_cuts` hold the ascending window borders, including the
    /// first and the last one. The windows of the last column also own the
    /// row padding behind them, which vector stores may write.
    pub(crate) fn split_windows_mut(
        &mut self,
        x_cuts: &[usize],
        y_cuts: &[usize],
    ) -> Vec<PlaneWindow<'_, T>> {
        let columns = x_cuts.len().saturating_sub(1);
        let (Some(&top), Some(&bottom), true) = (y_cuts.first(), y_cuts.last(), columns > 0) else {
            return Vec::new();
        };
        let mut rows = self.split_rows_mut(top, bottom).into_iter();
        let mut windows = Vec::with_capacity(columns * (y_cuts.len() - 1));
        for y_pair in y_cuts.windows(2) {
            let first = windows.len();
            windows.extend(x_cuts[..columns].iter().map(|&x0| PlaneWindow {
                x0,
                y0: y_pair[0],
                rows: Vec::with_capacity(y_pair[1] - y_pair[0]),
            }));
            for row in rows.by_ref().take(y_pair[1] - y_pair[0]) {
                let (_, mut rest) = row.split_at_mut(x_cuts[0]);
                for (column, window) in windows[first..].iter_mut().enumerate() {
                    if column + 1 == columns {
                        window.rows.push(std::mem::take(&mut rest));
                    } else {
                        let width = x_cuts[column + 1] - x_cuts[column];
                        let (head, tail) = std::mem::take(&mut rest).split_at_mut(width);
                        window.rows.push(head);
                        rest = tail;
                    }
                }
            }
        }
        windows
    }
    pub fn shrink_to(&mut self, xsize: usize, ysize: usize) -> Status {
        self.base.shrink_to(xsize, ysize)
    }
    /// PlaneBase's default move: transfer allocation ownership and retain the
    /// source scalar header. The source C++ raw address remains a nonowning
    /// alias; this Rust owner deliberately exposes no duplicate storage view.
    pub(crate) fn move_from(&mut self, source: &mut Self) {
        self.base.xsize = source.base.xsize;
        self.base.ysize = source.base.ysize;
        self.base.orig_xsize = source.base.orig_xsize;
        self.base.orig_ysize = source.base.orig_ysize;
        self.base.bytes_per_row = source.base.bytes_per_row;
        self.base.bytes = source.base.bytes.take();
        self.base.sizeof_t = source.base.sizeof_t;
    }
    pub fn swap(&mut self, other: &mut Self) {
        self.base.swap(&mut other.base);
    }
}
/// An exclusive view of one rectangle of a plane, addressed in the plane's own
/// coordinates: what a tile or group task of the source writes through its row
/// pointers. A write outside the rectangle panics instead of racing.
pub(crate) struct PlaneWindow<'a, T> {
    x0: usize,
    y0: usize,
    rows: Vec<&'a mut [T]>,
}
impl<T> PlaneWindow<'_, T> {
    /// The samples of plane row `y` from plane column `x` to the window's end.
    #[inline(always)]
    pub(crate) fn row_from(&self, x: usize, y: usize) -> &[T] {
        &self.rows[y - self.y0][x - self.x0..]
    }
    /// `row_from`, exclusively.
    #[inline(always)]
    pub(crate) fn row_from_mut(&mut self, x: usize, y: usize) -> &mut [T] {
        &mut self.rows[y - self.y0][x - self.x0..]
    }
}

pub type ImageSB = Plane<i8>;
pub type ImageB = Plane<u8>;
pub type ImageS = Plane<i16>;
pub type ImageU = Plane<u16>;
pub type ImageI = Plane<i32>;
pub type ImageF = Plane<f32>;

pub struct Image3<T: Sample> {
    planes: [Plane<T>; 3],
}
impl<T: Sample> Default for Image3<T> {
    fn default() -> Self {
        Self {
            planes: std::array::from_fn(|_| Plane::default()),
        }
    }
}
impl<T: Sample> Drop for Image3<T> {
    /// The implicit destructor destroys the plane array last to first.
    fn drop(&mut self) {
        for c in (0..3).rev() {
            drop(std::mem::take(&mut self.planes[c]));
        }
    }
}
impl<T: Sample> Image3<T> {
    pub const NUM_PLANES: usize = 3;
    /// Image3::Create through the native allocator boundary.
    pub fn create(xsize: usize, ysize: usize) -> StatusOr<Self> {
        Self::create_in(xsize, ysize, MemoryManagerPtr::NATIVE)
    }
    /// The source Image3::Create(memory_manager, xsize, ysize).
    pub fn create_in(
        xsize: usize,
        ysize: usize,
        memory_manager: MemoryManagerPtr,
    ) -> StatusOr<Self> {
        let plane0 = Plane::create_in(xsize, ysize, 0, memory_manager)?;
        let plane1 = Plane::create_in(xsize, ysize, 0, memory_manager)?;
        let plane2 = Plane::create_in(xsize, ysize, 0, memory_manager)?;
        Ok(Self {
            planes: [plane0, plane1, plane2],
        })
    }
    /// The implicit move assignment: each plane is assigned in order, so the
    /// old planes are released first to last. Plain Rust assignment instead
    /// runs the destructor's last-to-first order.
    pub fn assign(&mut self, mut source: Self) {
        for c in 0..3 {
            self.planes[c] = std::mem::take(&mut source.planes[c]);
        }
    }
    pub fn plane(&self, c: usize) -> &Plane<T> {
        &self.planes[c]
    }
    pub fn plane_mut(&mut self, c: usize) -> &mut Plane<T> {
        &mut self.planes[c]
    }
    pub(crate) fn planes_mut(&mut self) -> &mut [Plane<T>; 3] {
        &mut self.planes
    }
    #[inline(always)]
    pub fn plane_row(&self, c: usize, y: usize) -> &[T] {
        assert!(c < 3 && y < self.ysize());
        let stride = self.planes[0].bytes_per_row();
        self.planes[c].row_at(y.wrapping_mul(stride), stride)
    }
    pub fn plane_row_mut(&mut self, c: usize, y: usize) -> &mut [T] {
        assert!(c < 3 && y < self.ysize());
        let stride = self.planes[0].bytes_per_row();
        self.planes[c].row_at_mut(y.wrapping_mul(stride), stride)
    }
    /// Image3::PlaneRow of all three planes for one row, as the source's
    /// simultaneous row pointers: each uses plane zero's stride.
    pub(crate) fn plane_rows_mut(&mut self, y: usize) -> [&mut [T]; 3] {
        assert!(y < self.ysize());
        let stride = self.planes[0].bytes_per_row();
        let [plane0, plane1, plane2] = &mut self.planes;
        [
            plane0.row_at_mut(y.wrapping_mul(stride), stride),
            plane1.row_at_mut(y.wrapping_mul(stride), stride),
            plane2.row_at_mut(y.wrapping_mul(stride), stride),
        ]
    }
    /// `plane_rows_mut` of every row, as disjoint exclusive borrows.
    pub(crate) fn split_plane_rows_mut(&mut self) -> Vec<[&mut [T]; 3]> {
        let ysize = self.ysize();
        let stride = self.planes[0].bytes_per_row();
        let [plane0, plane1, plane2] = &mut self.planes;
        plane0
            .split_rows_at_mut(0, ysize, stride)
            .into_iter()
            .zip(plane1.split_rows_at_mut(0, ysize, stride))
            .zip(plane2.split_rows_at_mut(0, ysize, stride))
            .map(|((row0, row1), row2)| [row0, row1, row2])
            .collect()
    }
    /// Original Image3 move assignment, including the retained source headers.
    pub(crate) fn move_from(&mut self, source: &mut Self) {
        for c in 0..3 {
            self.planes[c].move_from(&mut source.planes[c]);
        }
    }
    pub fn swap(&mut self, other: &mut Self) {
        for c in 0..3 {
            other.planes[c].swap(&mut self.planes[c]);
        }
    }
    pub fn shrink_to(&mut self, xsize: usize, ysize: usize) -> Status {
        for plane in &mut self.planes {
            plane.shrink_to(xsize, ysize)?;
        }
        Ok(())
    }
    pub fn xsize(&self) -> usize {
        self.planes[0].xsize()
    }
    pub fn ysize(&self) -> usize {
        self.planes[0].ysize()
    }
    pub fn bytes_per_row(&self) -> usize {
        self.planes[0].bytes_per_row()
    }
    pub fn pixels_per_row(&self) -> isize {
        self.planes[0].pixels_per_row()
    }
    /// The source memory_manager(): that of the first plane.
    pub fn memory_manager(&self) -> MemoryManagerPtr {
        self.planes[0].memory_manager()
    }
}
pub type Image3B = Image3<u8>;
pub type Image3S = Image3<i16>;
pub type Image3U = Image3<u16>;
pub type Image3I = Image3<i32>;
pub type Image3F = Image3<f32>;

#[cfg(test)]
mod split_tests {
    use super::Plane;

    fn plane(xsize: usize, ysize: usize) -> Plane<u32> {
        Plane::create(xsize, ysize).unwrap()
    }

    #[test]
    fn split_rows_are_the_rows_of_the_plane() {
        let mut plane = plane(37, 9);
        for (i, row) in plane.split_rows_mut(2, 7).into_iter().enumerate() {
            row[..37].fill(i as u32 + 1);
        }
        for y in 0..9 {
            let expected = if (2..7).contains(&y) { y as u32 - 1 } else { 0 };
            assert_eq!(plane.row(y)[..37], [expected; 37], "row {y}");
        }
        assert!(plane.split_rows_mut(4, 4).is_empty());
        assert!(self::plane(0, 0).split_rows_mut(0, 0).is_empty());
    }

    #[test]
    fn split_windows_cover_the_grid_in_row_major_order() {
        let mut plane = plane(37, 9);
        let (x_cuts, y_cuts) = ([0, 16, 32, 37], [0, 4, 9]);
        let windows = plane.split_windows_mut(&x_cuts, &y_cuts);
        assert_eq!(windows.len(), 6);
        for (i, mut window) in windows.into_iter().enumerate() {
            let (column, row) = (i % 3, i / 3);
            for y in y_cuts[row]..y_cuts[row + 1] {
                for x in x_cuts[column]..x_cuts[column + 1] {
                    assert_eq!(window.row_from(x, y)[0], 0);
                    window.row_from_mut(x, y)[0] = i as u32 + 1;
                }
            }
        }
        for y in 0..9 {
            for x in 0..37 {
                let expected = (y / 4).min(1) * 3 + x / 16 + 1;
                assert_eq!(plane.row(y)[x], expected as u32, "{x},{y}");
            }
        }
        assert!(plane.split_windows_mut(&[], &[0, 9]).is_empty());
        assert!(plane.split_windows_mut(&[0, 37], &[]).is_empty());
    }

    #[test]
    #[should_panic(expected = "out of")]
    fn a_window_does_not_reach_its_neighbor() {
        let mut plane = plane(32, 4);
        let mut windows = plane.split_windows_mut(&[0, 16, 32], &[0, 4]);
        windows[0].row_from_mut(16, 0)[0] = 1;
    }
}
