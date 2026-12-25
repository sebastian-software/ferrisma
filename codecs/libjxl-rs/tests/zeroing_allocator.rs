// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.
//! Planes behind a `ZeroingAllocator` take their blocks already zeroed, and
//! behind any other manager are cleared by the port.
use jxl::jxl::image::Plane;
use jxl::jxl::memory_manager::{
    JxlMemoryManager, ZeroingAllocator, memory_manager_alloc, memory_manager_free,
};
use jxl::jxl::memory_manager_internal::MemoryManagerPtr;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;

#[derive(Default)]
struct Heap {
    blocks: RefCell<Vec<Vec<u8>>>,
    plain: Cell<usize>,
    zeroed: Cell<usize>,
    refuse: Cell<bool>,
}
impl Heap {
    fn block(&self, size: usize, fill: u8) -> *mut c_void {
        if self.refuse.get() {
            return std::ptr::null_mut();
        }
        let mut block = vec![fill; size];
        let address = block.as_mut_ptr();
        self.blocks.borrow_mut().push(block);
        address.cast()
    }
}
unsafe extern "C" fn plain(heap: *mut c_void, size: usize) -> *mut c_void {
    // SAFETY: Every manager in this test has a live `Heap` as its context.
    let heap = unsafe { &*heap.cast_const().cast::<Heap>() };
    heap.plain.set(heap.plain.get() + 1);
    heap.block(size, 0xa5)
}
unsafe extern "C" fn zeroed(heap: *mut c_void, size: usize) -> *mut c_void {
    // SAFETY: As in `plain`.
    let heap = unsafe { &*heap.cast_const().cast::<Heap>() };
    heap.zeroed.set(heap.zeroed.get() + 1);
    heap.block(size, 0)
}
unsafe extern "C" fn release(heap: *mut c_void, address: *mut c_void) {
    // SAFETY: As in `plain`.
    let heap = unsafe { &*heap.cast_const().cast::<Heap>() };
    heap.blocks
        .borrow_mut()
        .retain(|block| block.as_ptr() != address.cast_const().cast());
}

#[test]
fn planes_start_zeroed_and_other_requests_stay_plain() {
    let heap = Heap::default();
    let context = (&raw const heap).cast_mut().cast::<c_void>();
    let allocator = ZeroingAllocator::new(context, plain, zeroed, release);
    // SAFETY: The allocator and its heap outlive every use of the managers,
    // and `zeroed` returns zeroed blocks.
    let zeroing = unsafe { ZeroingAllocator::manager(&allocator) };
    let ordinary = JxlMemoryManager {
        opaque: context,
        alloc: Some(plain),
        free: Some(release),
    };
    // Miri gives a function several addresses, so the port may not recognize
    // the allocator there. It then clears the block itself. With this many
    // attempts it takes both ways.
    let attempts = if cfg!(miri) { 64 } else { 1 };
    let mut recognized = 0;
    let zeroing_plane = (&zeroing, (0, 1));
    for (manager, counts) in
        std::iter::repeat_n(zeroing_plane, attempts).chain([(&ordinary, (1, 0))])
    {
        heap.plain.set(0);
        heap.zeroed.set(0);
        // SAFETY: The manager is live and valid until the plane is dropped.
        let pointer = unsafe { MemoryManagerPtr::from_raw(manager) };
        let plane = Plane::<f32>::create_in(100, 7, 3, pointer).unwrap();
        assert!(plane.pixels().unwrap().iter().all(|v| v.to_bits() == 0));
        let actual = (heap.plain.get(), heap.zeroed.get());
        assert!(actual == counts || cfg!(miri) && actual == (1, 0));
        recognized += heap.zeroed.get();
        drop(plane);
        assert!(heap.blocks.borrow().is_empty());

        heap.refuse.set(true);
        assert!(Plane::<f32>::create_in(100, 7, 0, pointer).is_err());
        heap.refuse.set(false);
    }
    assert!(recognized > 0);

    heap.plain.set(0);
    // SAFETY: The manager is live; the block is released exactly once.
    unsafe {
        let block = memory_manager_alloc(&zeroing, 5);
        assert_eq!(*block.cast::<u8>(), 0xa5);
        memory_manager_free(&zeroing, block);
    }
    assert_eq!(heap.plain.get(), 1);
    assert!(heap.blocks.borrow().is_empty());
}
