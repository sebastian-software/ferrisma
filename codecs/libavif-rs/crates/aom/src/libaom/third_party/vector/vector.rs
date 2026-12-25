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
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::platform::c_assert;
use crate::types::*;
use libc::{free, malloc, memcpy};

unsafe extern "C-unwind" fn _vector_should_grow(vector: *mut Vector) -> bool {
    c_assert!(
        (*vector).size <= (*vector).capacity,
        c"vector->size <= vector->capacity",
        c"upstream/aom/third_party/vector/vector.c",
        35,
        c"_vector_should_grow"
    );
    return (*vector).size == (*vector).capacity;
}
unsafe extern "C-unwind" fn _vector_offset(
    vector: *mut Vector,
    index: usize,
) -> *mut core::ffi::c_void {
    return ((*vector).data as *mut u8).offset(index.wrapping_mul((*vector).element_size) as isize)
        as *mut core::ffi::c_void;
}
unsafe extern "C-unwind" fn _vector_assign(
    vector: *mut Vector,
    index: usize,
    element: *mut core::ffi::c_void,
) {
    let offset: *mut core::ffi::c_void = _vector_offset(vector, index);
    memcpy(offset, element, (*vector).element_size);
}
unsafe extern "C-unwind" fn _vector_reallocate(
    vector: *mut Vector,
    mut new_capacity: usize,
) -> i32 {
    let mut new_capacity_in_bytes: usize = 0;
    let mut old: *mut core::ffi::c_void = 0 as *mut core::ffi::c_void;
    c_assert!(
        !vector.is_null(),
        c"vector != NULL",
        c"upstream/aom/third_party/vector/vector.c",
        116,
        c"_vector_reallocate"
    );
    if new_capacity < VECTOR_MINIMUM_CAPACITY as usize {
        if (*vector).capacity > VECTOR_MINIMUM_CAPACITY as usize {
            new_capacity = VECTOR_MINIMUM_CAPACITY as usize;
        } else {
            return VECTOR_SUCCESS;
        }
    }
    new_capacity_in_bytes = new_capacity.wrapping_mul((*vector).element_size);
    old = (*vector).data;
    (*vector).data = malloc(new_capacity_in_bytes);
    if ((*vector).data).is_null() {
        return VECTOR_ERROR;
    }
    memcpy((*vector).data, old, aom_vector_byte_size(vector));
    (*vector).capacity = new_capacity;
    free(old);
    return VECTOR_SUCCESS;
}
unsafe extern "C-unwind" fn _vector_adjust_capacity(vector: *mut Vector) -> i32 {
    return _vector_reallocate(
        vector,
        if 1 as usize > ((*vector).size).wrapping_mul(2 as usize) {
            1 as usize
        } else {
            ((*vector).size).wrapping_mul(2 as usize)
        },
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_vector_setup")]
pub unsafe extern "C-unwind" fn aom_vector_setup(
    vector: *mut Vector,
    capacity: usize,
    element_size: usize,
) -> i32 {
    c_assert!(
        !vector.is_null(),
        c"vector != NULL",
        c"upstream/aom/third_party/vector/vector.c",
        168,
        c"aom_vector_setup"
    );
    if vector.is_null() {
        return VECTOR_ERROR;
    }
    (*vector).size = 0 as usize;
    (*vector).capacity = if 2 as usize > capacity {
        2 as usize
    } else {
        capacity
    };
    (*vector).element_size = element_size;
    (*vector).data = malloc(((*vector).capacity).wrapping_mul(element_size));
    return if ((*vector).data).is_null() {
        VECTOR_ERROR
    } else {
        VECTOR_SUCCESS
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_vector_destroy")]
pub unsafe extern "C-unwind" fn aom_vector_destroy(vector: *mut Vector) -> i32 {
    c_assert!(
        !vector.is_null(),
        c"vector != NULL",
        c"upstream/aom/third_party/vector/vector.c",
        266,
        c"aom_vector_destroy"
    );
    if vector.is_null() {
        return VECTOR_ERROR;
    }
    free((*vector).data);
    (*vector).data = core::ptr::null_mut::<core::ffi::c_void>();
    return VECTOR_SUCCESS;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_vector_push_back")]
pub unsafe extern "C-unwind" fn aom_vector_push_back(
    vector: *mut Vector,
    element: *mut core::ffi::c_void,
) -> i32 {
    c_assert!(
        !vector.is_null(),
        c"vector != NULL",
        c"upstream/aom/third_party/vector/vector.c",
        278,
        c"aom_vector_push_back"
    );
    c_assert!(
        !element.is_null(),
        c"element != NULL",
        c"upstream/aom/third_party/vector/vector.c",
        279,
        c"aom_vector_push_back"
    );
    if _vector_should_grow(vector) {
        if _vector_adjust_capacity(vector) == VECTOR_ERROR {
            return VECTOR_ERROR;
        }
    }
    _vector_assign(vector, (*vector).size, element);
    (*vector).size = ((*vector).size).wrapping_add(1);
    return VECTOR_SUCCESS;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_vector_is_initialized"
)]
pub unsafe extern "C-unwind" fn aom_vector_is_initialized(vector: *const Vector) -> bool {
    return !((*vector).data).is_null();
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_vector_byte_size")]
pub unsafe extern "C-unwind" fn aom_vector_byte_size(vector: *const Vector) -> usize {
    return ((*vector).size).wrapping_mul((*vector).element_size);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_vector_begin")]
pub unsafe extern "C-unwind" fn aom_vector_begin(vector: *mut Vector) -> VectorIterator {
    return aom_vector_iterator(vector, 0 as usize);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_vector_iterator")]
pub unsafe extern "C-unwind" fn aom_vector_iterator(
    vector: *mut Vector,
    index: usize,
) -> VectorIterator {
    let mut iterator: VectorIterator = {
        let init = VectorIterator {
            pointer: core::ptr::null_mut::<core::ffi::c_void>(),
            element_size: 0 as usize,
        };
        init
    };
    c_assert!(
        !vector.is_null(),
        c"vector != NULL",
        c"upstream/aom/third_party/vector/vector.c",
        480,
        c"aom_vector_iterator"
    );
    c_assert!(
        index <= (*vector).size,
        c"index <= vector->size",
        c"upstream/aom/third_party/vector/vector.c",
        481,
        c"aom_vector_iterator"
    );
    if vector.is_null() {
        return iterator;
    }
    if index > (*vector).size {
        return iterator;
    }
    if (*vector).element_size == 0 as usize {
        return iterator;
    }
    iterator.pointer = _vector_offset(vector, index);
    iterator.element_size = (*vector).element_size;
    return iterator;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_iterator_get")]
pub unsafe extern "C-unwind" fn aom_iterator_get(
    iterator: *mut VectorIterator,
) -> *mut core::ffi::c_void {
    return (*iterator).pointer;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_iterator_increment"
)]
pub unsafe extern "C-unwind" fn aom_iterator_increment(iterator: *mut VectorIterator) {
    c_assert!(
        !iterator.is_null(),
        c"iterator != NULL",
        c"upstream/aom/third_party/vector/vector.c",
        510,
        c"aom_iterator_increment"
    );
    (*iterator).pointer = ((*iterator).pointer as *mut u8).offset((*iterator).element_size as isize)
        as *mut core::ffi::c_void;
}
