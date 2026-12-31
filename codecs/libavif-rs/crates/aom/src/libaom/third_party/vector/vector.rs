/*
The MIT License(MIT)
Copyright(c) 2016 Peter Goldsborough

Permission is hereby granted, free of charge, to any person obtaining a copy of
this software and associated documentation files (the "Software"), to deal in
the Software without restriction, including without limitation the rights to
use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software is furnished to do so,
subject to the following conditions :

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS
FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.IN NO EVENT SHALL THE AUTHORS OR
COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER
IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN
CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
*/

// Ported from upstream/aom/third_party/vector/vector.c.

use core::ffi::c_void;

use crate::aom_mem::aom_mem::{aom_free, aom_malloc};
use crate::types::{Vector, VectorIterator, VECTOR_ERROR, VECTOR_SUCCESS};

#[forbid(unsafe_code)]
mod safe {
    use ::core::ffi::c_void;

    use crate::types::{
        Vector, VectorIterator, VECTOR_ERROR, VECTOR_MINIMUM_CAPACITY, VECTOR_SUCCESS,
    };

    const VECTOR_GROWTH_FACTOR: usize = 2;

    #[derive(Debug, PartialEq, Eq)]
    pub(super) enum ReallocPlan {
        NoOp,
        Realloc {
            new_capacity: usize,
            new_bytes: usize,
        },
        Overflow,
    }

    #[derive(Debug, PartialEq, Eq)]
    pub(super) enum ReallocAction {
        Done(i32),
        Alloc {
            new_capacity: usize,
            new_bytes: usize,
            copy_bytes: usize,
        },
    }

    #[inline]
    pub(super) fn should_grow(size: usize, capacity: usize) -> bool {
        debug_assert!(size <= capacity);
        size >= capacity
    }

    #[inline]
    pub(super) fn initial_capacity_and_bytes(
        capacity: usize,
        element_size: usize,
    ) -> Option<(usize, usize)> {
        let cap = capacity.max(VECTOR_MINIMUM_CAPACITY as usize);
        let bytes = cap.checked_mul(element_size)?;
        Some((cap, bytes))
    }

    #[inline]
    pub(super) fn growth_capacity(size: usize) -> Option<usize> {
        Some(size.checked_mul(VECTOR_GROWTH_FACTOR)?.max(1))
    }

    #[inline]
    pub(super) fn plan_reallocation(
        current_capacity: usize,
        requested_capacity: usize,
        element_size: usize,
    ) -> ReallocPlan {
        let min_cap = VECTOR_MINIMUM_CAPACITY as usize;
        let new_capacity = if requested_capacity < min_cap {
            if current_capacity == 0 || current_capacity > min_cap {
                min_cap
            } else {
                return ReallocPlan::NoOp;
            }
        } else {
            requested_capacity
        };
        match new_capacity.checked_mul(element_size) {
            Some(new_bytes) => ReallocPlan::Realloc {
                new_capacity,
                new_bytes,
            },
            None => ReallocPlan::Overflow,
        }
    }

    #[inline]
    pub(super) fn prepare_reallocate(vec: &Vector, requested_capacity: usize) -> ReallocAction {
        let (new_capacity, new_bytes) =
            match plan_reallocation(vec.capacity, requested_capacity, vec.element_size) {
                ReallocPlan::NoOp => return ReallocAction::Done(VECTOR_SUCCESS),
                ReallocPlan::Overflow => return ReallocAction::Done(VECTOR_ERROR),
                ReallocPlan::Realloc {
                    new_capacity,
                    new_bytes,
                } => (new_capacity, new_bytes),
            };
        let Some(copy_bytes) = vec.size.checked_mul(vec.element_size) else {
            return ReallocAction::Done(VECTOR_ERROR);
        };
        if copy_bytes > new_bytes {
            return ReallocAction::Done(VECTOR_ERROR);
        }
        ReallocAction::Alloc {
            new_capacity,
            new_bytes,
            copy_bytes,
        }
    }

    #[inline]
    pub(super) fn empty_vector(element_size: usize) -> Vector {
        Vector {
            size: 0,
            capacity: 0,
            element_size,
            data: ::core::ptr::null_mut(),
        }
    }

    #[inline]
    pub(super) fn finish_setup(
        capacity: usize,
        element_size: usize,
        data: *mut c_void,
    ) -> (Vector, i32) {
        if data.is_null() {
            (empty_vector(element_size), VECTOR_ERROR)
        } else {
            (
                Vector {
                    size: 0,
                    capacity,
                    element_size,
                    data,
                },
                VECTOR_SUCCESS,
            )
        }
    }

    #[inline]
    pub(super) fn clear_destroyed(vec: &mut Vector) -> i32 {
        vec.size = 0;
        vec.capacity = 0;
        VECTOR_SUCCESS
    }

    #[inline]
    pub(super) fn vector_is_initialized(vector: &Vector) -> bool {
        !vector.data.is_null()
    }

    #[inline]
    pub(super) fn vector_byte_size(vector: &Vector) -> usize {
        vector.size.wrapping_mul(vector.element_size)
    }

    #[inline]
    pub(super) fn push_growth_target(vec: &Vector) -> Result<Option<usize>, ()> {
        if !vector_is_initialized(vec) || vec.size > vec.capacity {
            return Err(());
        }
        if should_grow(vec.size, vec.capacity) {
            Ok(Some(growth_capacity(vec.size).ok_or(())?))
        } else {
            Ok(None)
        }
    }

    #[inline]
    pub(super) fn push_slot_offset(vec: &Vector) -> Option<(usize, usize)> {
        let offset = vec.size.checked_mul(vec.element_size)?;
        let new_size = vec.size.checked_add(1)?;
        let cap_bytes = vec.capacity.checked_mul(vec.element_size)?;
        if offset.checked_add(vec.element_size)? > cap_bytes || offset > isize::MAX as usize {
            return None;
        }
        Some((offset, new_size))
    }

    #[inline]
    pub(super) fn checked_iterator_offset(vec: &Vector, index: usize) -> Option<usize> {
        if !vector_is_initialized(vec)
            || vec.size > vec.capacity
            || index > vec.size
            || vec.element_size == 0
        {
            return None;
        }
        let offset = index.checked_mul(vec.element_size)?;
        (offset <= isize::MAX as usize).then_some(offset)
    }

    #[inline]
    pub(super) fn empty_iterator() -> VectorIterator {
        VectorIterator {
            pointer: ::core::ptr::null_mut(),
            element_size: 0,
        }
    }

    #[inline]
    pub(super) fn advance_iterator(iter: &mut VectorIterator) {
        iter.pointer = iter
            .pointer
            .cast::<u8>()
            .wrapping_add(iter.element_size)
            .cast();
    }
}

use core::ptr::{copy_nonoverlapping as copy_no, null_mut as nm, replace};

// SAFETY: `vec` is an initialized `Vector` whose `data` (when non-null) was
// allocated by `aom_malloc` for `vec.capacity * vec.element_size` bytes with
// `vec.size <= vec.capacity`.
unsafe fn vector_reallocate(vec: &mut Vector, req: usize) -> i32 {
    let (nc, nb, cp) = match safe::prepare_reallocate(vec, req) {
        safe::ReallocAction::Done(s) => return s,
        safe::ReallocAction::Alloc {
            new_capacity: c,
            new_bytes: b,
            copy_bytes: p,
        } => (c, b, p),
    };
    let nd = aom_malloc(nb);
    if nd.is_null() {
        return VECTOR_ERROR;
    }
    if cp > 0 && !vec.data.is_null() {
        copy_no(vec.data.cast::<u8>(), nd.cast(), cp);
    }
    aom_free(replace(&mut vec.data, nd));
    vec.capacity = nc;
    VECTOR_SUCCESS
}

// SAFETY: caller guarantees `vector` is either null or valid for writing a
// (possibly uninitialized) `Vector`.
pub unsafe extern "C-unwind" fn aom_vector_setup(v: *mut Vector, cap: usize, es: usize) -> i32 {
    if v.is_null() {
        return VECTOR_ERROR;
    }
    let Some((c, b)) = safe::initial_capacity_and_bytes(cap, es) else {
        v.write(safe::empty_vector(es));
        return VECTOR_ERROR;
    };
    let (vec, st) = safe::finish_setup(c, es, aom_malloc(b));
    v.write(vec);
    st
}

// SAFETY: caller guarantees `vector` is either null or points to a `Vector`
// initialized by `aom_vector_setup` (or already destroyed).
pub unsafe extern "C-unwind" fn aom_vector_destroy(v: *mut Vector) -> i32 {
    let Some(vec) = v.as_mut() else {
        return VECTOR_ERROR;
    };
    aom_free(replace(&mut vec.data, nm()));
    safe::clear_destroyed(vec)
}

// SAFETY: caller guarantees `vector` is either null or points to an
// initialized `Vector`, and `element` is either null or points to at least
// `(*vector).element_size` readable bytes not aliasing `(*vector).data`.
pub unsafe extern "C-unwind" fn aom_vector_push_back(v: *mut Vector, el: *mut c_void) -> i32 {
    let (Some(vec), false) = (v.as_mut(), el.is_null()) else {
        return VECTOR_ERROR;
    };
    match safe::push_growth_target(vec) {
        Err(()) => return VECTOR_ERROR,
        Ok(Some(n)) if vector_reallocate(vec, n) == VECTOR_ERROR => return VECTOR_ERROR,
        Ok(_) => {}
    }
    let Some((off, ns)) = safe::push_slot_offset(vec) else {
        return VECTOR_ERROR;
    };
    if vec.element_size > 0 {
        copy_no(
            el.cast::<u8>(),
            vec.data.cast::<u8>().add(off),
            vec.element_size,
        );
    }
    vec.size = ns;
    VECTOR_SUCCESS
}

// SAFETY: caller guarantees `vector` is either null or points to an
// initialized `Vector`.
pub unsafe extern "C-unwind" fn aom_vector_is_initialized(v: *const Vector) -> bool {
    v.as_ref().is_some_and(safe::vector_is_initialized)
}

// SAFETY: caller guarantees `vector` is either null or points to an
// initialized `Vector`.
pub unsafe extern "C-unwind" fn aom_vector_byte_size(v: *const Vector) -> usize {
    v.as_ref().map_or(0, safe::vector_byte_size)
}

// SAFETY: caller guarantees `vector` is either null or points to an
// initialized `Vector` whose `data` covers `size * element_size` bytes.
pub unsafe extern "C-unwind" fn aom_vector_begin(v: *mut Vector) -> VectorIterator {
    aom_vector_iterator(v, 0)
}

// SAFETY: caller guarantees `vector` is either null or points to an
// initialized `Vector` whose `data` covers `size * element_size` bytes.
pub unsafe extern "C-unwind" fn aom_vector_iterator(v: *mut Vector, i: usize) -> VectorIterator {
    let Some((vec, off)) = v
        .as_ref()
        .and_then(|v| Some((v, safe::checked_iterator_offset(v, i)?)))
    else {
        return safe::empty_iterator();
    };
    let pointer = vec.data.cast::<u8>().add(off).cast();
    VectorIterator {
        pointer,
        element_size: vec.element_size,
    }
}

// SAFETY: caller guarantees `iterator` is non-null and points to an
// initialized `VectorIterator`.
pub unsafe extern "C-unwind" fn aom_iterator_get(iterator: *mut VectorIterator) -> *mut c_void {
    (*iterator).pointer
}

// SAFETY: caller guarantees `iterator` is non-null and points to an
// initialized `VectorIterator`.
pub unsafe extern "C-unwind" fn aom_iterator_increment(iterator: *mut VectorIterator) {
    safe::advance_iterator(&mut *iterator);
}

#[cfg(test)]
mod tests {
    use core::mem::MaybeUninit;

    use super::*;
    use crate::types::{AOM_MAX_ALLOCABLE_MEMORY, VECTOR_MINIMUM_CAPACITY};

    #[test]
    fn setup_push_grow_iterate_and_destroy() {
        let mut slot = MaybeUninit::<Vector>::uninit();
        // SAFETY: exercises the full `Vector` lifecycle on stack storage.
        unsafe {
            assert_eq!(
                aom_vector_setup(slot.as_mut_ptr(), 1, core::mem::size_of::<u64>()),
                VECTOR_SUCCESS
            );
            let vec = slot.as_mut_ptr();
            assert!(aom_vector_is_initialized(vec));
            assert_eq!((*vec).size, 0);
            assert_eq!((*vec).capacity, VECTOR_MINIMUM_CAPACITY as usize);
            assert_eq!(aom_vector_byte_size(vec), 0);

            // Push enough elements to force multiple capacity doublings (2 -> 4 -> 8 -> 16 -> 32).
            for i in 0..25u64 {
                let mut val = i * 100 + 7;
                assert_eq!(
                    aom_vector_push_back(vec, (&raw mut val).cast()),
                    VECTOR_SUCCESS
                );
            }
            assert_eq!((*vec).size, 25);
            assert!((*vec).capacity >= 25);
            assert_eq!(aom_vector_byte_size(vec), 25 * core::mem::size_of::<u64>());

            // Walk with `aom_vector_begin` / `aom_iterator_get` / `aom_iterator_increment`.
            let mut it = aom_vector_begin(vec);
            for i in 0..25u64 {
                let got = *aom_iterator_get(&raw mut it).cast::<u64>();
                assert_eq!(got, i * 100 + 7);
                aom_iterator_increment(&raw mut it);
            }

            // Direct indexed iterator, end iterator, and out-of-bounds iterator.
            let mut it10 = aom_vector_iterator(vec, 10);
            assert_eq!(*aom_iterator_get(&raw mut it10).cast::<u64>(), 1007);
            let end_it = aom_vector_iterator(vec, 25);
            assert!(!end_it.pointer.is_null());
            assert_eq!(end_it.pointer, it.pointer);
            let oob_it = aom_vector_iterator(vec, 26);
            assert!(oob_it.pointer.is_null());

            // Destroy and verify idempotent second destroy.
            assert_eq!(aom_vector_destroy(vec), VECTOR_SUCCESS);
            assert!(!aom_vector_is_initialized(vec));
            assert_eq!(aom_vector_byte_size(vec), 0);
            assert_eq!(aom_vector_destroy(vec), VECTOR_SUCCESS);
        }
    }

    #[test]
    fn reallocate_reserve_and_oom_preserves_existing_data_without_leaks() {
        let mut slot = MaybeUninit::<Vector>::uninit();
        // SAFETY: tests explicit capacity reservation and OOM recovery on an
        // initialized `Vector`.
        unsafe {
            assert_eq!(
                aom_vector_setup(slot.as_mut_ptr(), 2, core::mem::size_of::<u32>()),
                VECTOR_SUCCESS
            );
            let vec = slot.assume_init_mut();
            for mut v in [11u32, 22u32] {
                assert_eq!(
                    aom_vector_push_back(vec, (&raw mut v).cast()),
                    VECTOR_SUCCESS
                );
            }

            // Explicit reserve grows capacity and preserves existing contents.
            assert_eq!(vector_reallocate(vec, 16), VECTOR_SUCCESS);
            assert_eq!(vec.capacity, 16);
            assert_eq!(vec.size, 2);

            // Reallocation below minimum capacity clamps to `VECTOR_MINIMUM_CAPACITY`.
            assert_eq!(vector_reallocate(vec, 1), VECTOR_SUCCESS);
            assert_eq!(vec.capacity, VECTOR_MINIMUM_CAPACITY as usize);

            // Reallocating below minimum when already at minimum is a no-op.
            let prev_ptr = vec.data;
            assert_eq!(vector_reallocate(vec, 1), VECTOR_SUCCESS);
            assert_eq!(vec.data, prev_ptr);

            // Reallocating beyond `AOM_MAX_ALLOCABLE_MEMORY` fails cleanly on OOM
            // while preserving `vec.data`, `vec.size`, and `vec.capacity`.
            let oom_cap = (AOM_MAX_ALLOCABLE_MEMORY as usize / core::mem::size_of::<u32>()) + 1;
            assert_eq!(vector_reallocate(vec, oom_cap), VECTOR_ERROR);
            assert_eq!(vec.data, prev_ptr);
            assert_eq!(vec.size, 2);
            assert_eq!(vec.capacity, VECTOR_MINIMUM_CAPACITY as usize);

            // Multiplication overflow also fails cleanly without mutating state.
            assert_eq!(vector_reallocate(vec, usize::MAX), VECTOR_ERROR);
            assert_eq!(vec.data, prev_ptr);

            // Original elements must still be intact.
            let mut it = aom_vector_begin(vec);
            assert_eq!(*aom_iterator_get(&raw mut it).cast::<u32>(), 11);
            aom_iterator_increment(&raw mut it);
            assert_eq!(*aom_iterator_get(&raw mut it).cast::<u32>(), 22);

            assert_eq!(aom_vector_destroy(vec), VECTOR_SUCCESS);
        }
    }

    #[test]
    fn setup_oom_overflow_null_and_zero_element_size() {
        // Null pointers are rejected without crashing.
        // SAFETY: null pointers are explicitly handled by these functions.
        unsafe {
            assert_eq!(aom_vector_setup(core::ptr::null_mut(), 4, 8), VECTOR_ERROR);
            assert_eq!(aom_vector_destroy(core::ptr::null_mut()), VECTOR_ERROR);
            let mut elem = 42u32;
            assert_eq!(
                aom_vector_push_back(core::ptr::null_mut(), (&raw mut elem).cast()),
                VECTOR_ERROR
            );
            assert!(!aom_vector_is_initialized(core::ptr::null()));
            assert_eq!(aom_vector_byte_size(core::ptr::null()), 0);
            assert!(aom_vector_begin(core::ptr::null_mut()).pointer.is_null());
        }

        // Setup OOM & overflow leave `Vector` cleanly uninitialized and destroyable.
        let mut slot = MaybeUninit::<Vector>::uninit();
        // SAFETY: `slot` is valid for writes by `aom_vector_setup`.
        unsafe {
            let vec = slot.as_mut_ptr();
            assert_eq!(aom_vector_setup(vec, usize::MAX, 8), VECTOR_ERROR);
            assert!(!aom_vector_is_initialized(vec));
            assert_eq!(aom_vector_destroy(vec), VECTOR_SUCCESS);

            let oom_cap = (AOM_MAX_ALLOCABLE_MEMORY as usize / 8) + 1;
            assert_eq!(aom_vector_setup(vec, oom_cap, 8), VECTOR_ERROR);
            assert!(!aom_vector_is_initialized(vec));
            let mut elem = 1u64;
            assert_eq!(
                aom_vector_push_back(vec, (&raw mut elem).cast()),
                VECTOR_ERROR
            );
            assert_eq!(aom_vector_destroy(vec), VECTOR_SUCCESS);

            // Zero element size succeeds setup/push and yields empty iterators.
            assert_eq!(aom_vector_setup(vec, 2, 0), VECTOR_SUCCESS);
            assert!(aom_vector_is_initialized(vec));
            assert_eq!(
                aom_vector_push_back(vec, (&raw mut elem).cast()),
                VECTOR_SUCCESS
            );
            assert_eq!((*vec).size, 1);
            assert_eq!(aom_vector_byte_size(vec), 0);
            assert!(aom_vector_begin(vec).pointer.is_null());
            assert_eq!(
                aom_vector_push_back(vec, core::ptr::null_mut()),
                VECTOR_ERROR
            );
            assert_eq!(aom_vector_destroy(vec), VECTOR_SUCCESS);
        }
    }

    #[test]
    fn planning_helpers_edge_cases() {
        assert_eq!(safe::growth_capacity(0), Some(1));
        assert_eq!(safe::growth_capacity(4), Some(8));
        assert_eq!(safe::growth_capacity(usize::MAX), None);
        assert_eq!(
            safe::plan_reallocation(0, 1, 8),
            safe::ReallocPlan::Realloc {
                new_capacity: VECTOR_MINIMUM_CAPACITY as usize,
                new_bytes: (VECTOR_MINIMUM_CAPACITY as usize) * 8,
            }
        );
        assert_eq!(
            safe::plan_reallocation(VECTOR_MINIMUM_CAPACITY as usize, 1, 8),
            safe::ReallocPlan::NoOp
        );
        assert_eq!(
            safe::plan_reallocation(2, usize::MAX, 2),
            safe::ReallocPlan::Overflow
        );

        // Rule A negative tests: corrupt/overflowing states are safely rejected.
        let mut sentinel = 0u8;
        let corrupt = Vector {
            size: 5,
            capacity: 2,
            element_size: 4,
            data: (&raw mut sentinel).cast(),
        };
        assert_eq!(safe::push_growth_target(&corrupt), Err(()));
        assert_eq!(safe::checked_iterator_offset(&corrupt, 0), None);
        assert_eq!(safe::push_slot_offset(&corrupt), None);

        let huge_offset = Vector {
            size: usize::MAX / 2,
            capacity: usize::MAX / 2 + 1,
            element_size: 4,
            data: (&raw mut sentinel).cast(),
        };
        assert_eq!(safe::push_slot_offset(&huge_offset), None);
        assert_eq!(
            safe::checked_iterator_offset(&huge_offset, usize::MAX / 2),
            None
        );
        assert_eq!(
            safe::prepare_reallocate(&corrupt, 1),
            safe::ReallocAction::Done(VECTOR_SUCCESS)
        );
        assert_eq!(
            safe::prepare_reallocate(&corrupt, 2),
            safe::ReallocAction::Done(VECTOR_ERROR)
        );
        assert_eq!(
            safe::prepare_reallocate(&corrupt, 4),
            safe::ReallocAction::Done(VECTOR_ERROR)
        );
    }
}
