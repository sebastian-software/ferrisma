/*
 * Copyright (c) 2016, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */
//
// Multi-threaded worker
//
// Original source:
//  https://chromium.googlesource.com/webm/libwebp

// Enable GNU extensions in glibc so that we can call pthread_setname_np().
// This must be before any #include statements.

// Ported from upstream/aom/aom_util/aom_thread.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_mem::aom_mem::{aom_calloc, aom_free};
use crate::platform::pthread_attr_t;
#[cfg(unix)]
use crate::platform::pthread_t;
use crate::types::*;
use libc::memset;
#[cfg(unix)]
use libc::strncpy;

use crate::platform::{sync_op, SyncOp};
#[cfg(target_os = "macos")]
#[repr(C)]
pub struct ferrisma_pthread(
    [u8; 0],
    core::marker::PhantomData<(*mut u8, core::marker::PhantomPinned)>,
);
unsafe extern "C-unwind" fn thread_loop(ptr: *mut core::ffi::c_void) -> *mut core::ffi::c_void {
    let worker: *mut AVxWorker = ptr as *mut AVxWorker;
    #[cfg(target_os = "macos")]
    if !((*worker).thread_name).is_null() {
        let mut thread_name: [core::ffi::c_char; 64] = [0; 64];
        strncpy(
            thread_name.as_mut_ptr(),
            (*worker).thread_name,
            (::core::mem::size_of::<[core::ffi::c_char; 64]>() as usize).wrapping_sub(1 as usize),
        );
        thread_name[(::core::mem::size_of::<[core::ffi::c_char; 64]>() as usize)
            .wrapping_sub(1 as usize) as usize] = '\0' as i32 as core::ffi::c_char;
        pthread_setname_np(thread_name.as_mut_ptr());
    }
    #[cfg(target_os = "linux")]
    if !((*worker).thread_name).is_null() {
        let mut thread_name: [core::ffi::c_char; 16] = [0; 16];
        strncpy(
            thread_name.as_mut_ptr(),
            (*worker).thread_name,
            (::core::mem::size_of::<[core::ffi::c_char; 16]>() as usize).wrapping_sub(1 as usize),
        );
        thread_name[(::core::mem::size_of::<[core::ffi::c_char; 16]>() as usize)
            .wrapping_sub(1 as usize) as usize] = '\0' as i32 as core::ffi::c_char;
        pthread_setname_np(pthread_self(), thread_name.as_mut_ptr());
    }
    sync_op(SyncOp::MutexLock(&raw mut (*(*worker).impl_).mutex_));
    loop {
        while (*worker).status_ as u32 == AVX_WORKER_STATUS_OK as i32 as u32 {
            sync_op(SyncOp::CondWait(
                &raw mut (*(*worker).impl_).condition_,
                &raw mut (*(*worker).impl_).mutex_,
            ));
        }
        if (*worker).status_ as u32 == AVX_WORKER_STATUS_WORKING as i32 as u32 {
            sync_op(SyncOp::MutexUnlock(&raw mut (*(*worker).impl_).mutex_));
            #[cfg(target_os = "windows")]
            if let Err(payload) =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
                    execute(worker)
                }))
            {
                sync_op(SyncOp::MutexLock(&raw mut (*(*worker).impl_).mutex_));
                (*worker).had_error = 1;
                (*worker).status_ = AVX_WORKER_STATUS_NOT_OK;
                sync_op(SyncOp::CondSignal(&raw mut (*(*worker).impl_).condition_));
                sync_op(SyncOp::MutexUnlock(&raw mut (*(*worker).impl_).mutex_));
                std::panic::resume_unwind(payload);
            }
            #[cfg(unix)]
            execute(worker);
            sync_op(SyncOp::MutexLock(&raw mut (*(*worker).impl_).mutex_));
            if cfg!(debug_assertions) as i32 != 0
                && !((*worker).status_ as u32 == AVX_WORKER_STATUS_WORKING as i32 as u32)
            {
                crate::platform::ferrisma_assert_fail(
                    b"worker->status_ == AVX_WORKER_STATUS_WORKING\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/aom_util/aom_thread.c\0" as *const u8
                        as *const core::ffi::c_char,
                    86 as u32,
                    (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(
                        *b"thread_loop\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            (*worker).status_ = AVX_WORKER_STATUS_OK;
            sync_op(SyncOp::CondSignal(&raw mut (*(*worker).impl_).condition_));
        } else {
            if cfg!(debug_assertions) as i32 != 0
                && !((*worker).status_ as u32 == AVX_WORKER_STATUS_NOT_OK as i32 as u32)
            {
                crate::platform::ferrisma_assert_fail(
                    b"worker->status_ == AVX_WORKER_STATUS_NOT_OK\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/aom_util/aom_thread.c\0" as *const u8
                        as *const core::ffi::c_char,
                    91 as u32,
                    (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(
                        *b"thread_loop\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            break;
        }
    }
    sync_op(SyncOp::MutexUnlock(&raw mut (*(*worker).impl_).mutex_));
    return THREAD_EXIT_SUCCESS;
}
unsafe extern "C-unwind" fn change_state(worker: *mut AVxWorker, new_status: AVxWorkerStatus) {
    if ((*worker).impl_).is_null() {
        return;
    }
    sync_op(SyncOp::MutexLock(&raw mut (*(*worker).impl_).mutex_));
    if (*worker).status_ as u32 >= AVX_WORKER_STATUS_OK as i32 as u32 {
        while (*worker).status_ as u32 == AVX_WORKER_STATUS_WORKING as i32 as u32 {
            sync_op(SyncOp::CondWait(
                &raw mut (*(*worker).impl_).condition_,
                &raw mut (*(*worker).impl_).mutex_,
            ));
        }
        if (*worker).status_ as u32 == AVX_WORKER_STATUS_OK as i32 as u32
            && new_status as u32 != AVX_WORKER_STATUS_OK as i32 as u32
        {
            (*worker).status_ = new_status;
            sync_op(SyncOp::CondSignal(&raw mut (*(*worker).impl_).condition_));
        }
    }
    sync_op(SyncOp::MutexUnlock(&raw mut (*(*worker).impl_).mutex_));
}
unsafe extern "C-unwind" fn init(worker: *mut AVxWorker) {
    memset(
        worker as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<AVxWorker>() as usize,
    );
    (*worker).status_ = AVX_WORKER_STATUS_NOT_OK;
}
unsafe extern "C-unwind" fn sync(worker: *mut AVxWorker) -> i32 {
    change_state(worker, AVX_WORKER_STATUS_OK);
    if cfg!(debug_assertions) as i32 != 0
        && !((*worker).status_ as u32 <= AVX_WORKER_STATUS_OK as i32 as u32)
    {
        crate::platform::ferrisma_assert_fail(
            b"worker->status_ <= AVX_WORKER_STATUS_OK\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_util/aom_thread.c\0" as *const u8 as *const core::ffi::c_char,
            134 as u32,
            (::core::mem::transmute::<[u8; 5], [core::ffi::c_char; 5]>(*b"sync\0")).as_ptr(),
        );
    } else {
    };
    return ((*worker).had_error == 0) as i32;
}
unsafe extern "C-unwind" fn reset(worker: *mut AVxWorker) -> i32 {
    let mut kMinStackSize: usize = 0;
    let mut stacksize: usize = 0;
    let mut attr: pthread_attr_t = core::mem::zeroed();
    let mut current_block: u64;
    let mut ok: i32 = 1;
    if ((*worker).status_ as u32) < AVX_WORKER_STATUS_OK as i32 as u32
        && !((*worker).impl_).is_null()
    {
        return 0;
    }
    (*worker).had_error = 0;
    if ((*worker).status_ as u32) < AVX_WORKER_STATUS_OK as i32 as u32 {
        (*worker).impl_ = aom_calloc(1 as usize, ::core::mem::size_of::<AVxWorkerImpl>() as usize)
            as *mut AVxWorkerImpl;
        if ((*worker).impl_).is_null() {
            return 0;
        }
        if sync_op(SyncOp::MutexInit(
            &raw mut (*(*worker).impl_).mutex_,
            core::ptr::null(),
        )) != 0
        {
            current_block = 0;
        } else if sync_op(SyncOp::CondInit(
            &raw mut (*(*worker).impl_).condition_,
            core::ptr::null(),
        )) != 0
        {
            sync_op(SyncOp::MutexDestroy(&raw mut (*(*worker).impl_).mutex_));
            current_block = 0;
        } else {
            #[cfg(unix)]
            {
                attr = core::mem::zeroed();
                if pthread_attr_init(&raw mut attr) != 0 {
                    current_block = 1;
                } else {
                    kMinStackSize = (256 * 1024) as usize;
                    stacksize = 0;
                    if pthread_attr_getstacksize(&raw mut attr, &raw mut stacksize) == 0
                        && stacksize < kMinStackSize
                        && pthread_attr_setstacksize(&raw mut attr, kMinStackSize) != 0
                    {
                        pthread_attr_destroy(&raw mut attr);
                        current_block = 1;
                    } else {
                        sync_op(SyncOp::MutexLock(&raw mut (*(*worker).impl_).mutex_));
                        ok = (pthread_create(
                            &raw mut (*(*worker).impl_).thread_,
                            &raw mut attr,
                            Some(thread_loop),
                            worker as *mut core::ffi::c_void,
                        ) == 0) as i32;
                        if ok != 0 {
                            (*worker).status_ = AVX_WORKER_STATUS_OK;
                        }
                        sync_op(SyncOp::MutexUnlock(&raw mut (*(*worker).impl_).mutex_));
                        pthread_attr_destroy(&raw mut attr);
                        current_block = if ok == 0 { 1 } else { 3 };
                    }
                }
            }
            #[cfg(target_os = "windows")]
            {
                let _ = (&mut attr, &mut stacksize, &mut kMinStackSize);
                sync_op(SyncOp::MutexLock(&raw mut (*(*worker).impl_).mutex_));
                let worker_addr = worker as usize;
                ok = match std::thread::Builder::new().spawn(move || unsafe {
                    thread_loop(worker_addr as *mut core::ffi::c_void) as usize
                }) {
                    Ok(handle) => {
                        (*(*worker).impl_).thread_ =
                            Box::into_raw(Box::new(handle)).cast::<core::ffi::c_void>();
                        (*worker).status_ = AVX_WORKER_STATUS_OK;
                        1
                    }
                    Err(_) => 0,
                };
                sync_op(SyncOp::MutexUnlock(&raw mut (*(*worker).impl_).mutex_));
                current_block = if ok == 0 { 1 } else { 3 };
            }
            if current_block != 3 {
                sync_op(SyncOp::MutexDestroy(&raw mut (*(*worker).impl_).mutex_));
                sync_op(SyncOp::CondDestroy(&raw mut (*(*worker).impl_).condition_));
                current_block = 0;
            }
        }
        match current_block {
            3 => {}
            _ => {
                aom_free((*worker).impl_ as *mut core::ffi::c_void);
                (*worker).impl_ = 0 as *mut AVxWorkerImpl;
                return 0;
            }
        }
    } else if (*worker).status_ as u32 > AVX_WORKER_STATUS_OK as i32 as u32 {
        ok = sync(worker);
    }
    if cfg!(debug_assertions) as i32 != 0
        && !(ok == 0 || (*worker).status_ as u32 == AVX_WORKER_STATUS_OK as i32 as u32)
    {
        crate::platform::ferrisma_assert_fail(
            b"!ok || (worker->status_ == AVX_WORKER_STATUS_OK)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/aom_util/aom_thread.c\0" as *const u8 as *const core::ffi::c_char,
            193 as u32,
            (::core::mem::transmute::<[u8; 6], [core::ffi::c_char; 6]>(*b"reset\0")).as_ptr(),
        );
    } else {
    };
    return ok;
}
unsafe extern "C-unwind" fn execute(worker: *mut AVxWorker) {
    if ((*worker).hook).is_some() {
        (*worker).had_error |=
            (((*worker).hook).expect("non-null function pointer")((*worker).data1, (*worker).data2)
                == 0) as i32;
    }
}
unsafe extern "C-unwind" fn launch(worker: *mut AVxWorker) {
    change_state(worker, AVX_WORKER_STATUS_WORKING);
}
unsafe extern "C-unwind" fn end(worker: *mut AVxWorker) {
    if !((*worker).impl_).is_null() {
        change_state(worker, AVX_WORKER_STATUS_NOT_OK);
        #[cfg(unix)]
        pthread_join((*(*worker).impl_).thread_, 0 as *mut *mut core::ffi::c_void);
        #[cfg(target_os = "windows")]
        let join_result = if !((*(*worker).impl_).thread_).is_null() {
            let handle = Box::from_raw(
                (*(*worker).impl_)
                    .thread_
                    .cast::<std::thread::JoinHandle<usize>>(),
            );
            (*(*worker).impl_).thread_ = core::ptr::null_mut();
            handle.join()
        } else {
            Ok(0)
        };
        sync_op(SyncOp::MutexDestroy(&raw mut (*(*worker).impl_).mutex_));
        sync_op(SyncOp::CondDestroy(&raw mut (*(*worker).impl_).condition_));
        aom_free((*worker).impl_ as *mut core::ffi::c_void);
        (*worker).impl_ = 0 as *mut AVxWorkerImpl;
        #[cfg(target_os = "windows")]
        if let Err(payload) = join_result {
            std::panic::resume_unwind(payload);
        }
    }
    if cfg!(debug_assertions) as i32 != 0
        && !((*worker).status_ as u32 == AVX_WORKER_STATUS_NOT_OK as i32 as u32)
    {
        crate::platform::ferrisma_assert_fail(
            b"worker->status_ == AVX_WORKER_STATUS_NOT_OK\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/aom_util/aom_thread.c\0" as *const u8 as *const core::ffi::c_char,
            225 as u32,
            (::core::mem::transmute::<[u8; 4], [core::ffi::c_char; 4]>(*b"end\0")).as_ptr(),
        );
    } else {
    };
}
static mut g_worker_interface: AVxWorkerInterface = {
    let init = AVxWorkerInterface {
        init: Some(init),
        reset: Some(reset),
        sync: Some(sync),
        launch: Some(launch),
        execute: Some(execute),
        end: Some(end),
    };
    init
};
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_set_worker_interface"
)]
pub unsafe extern "C-unwind" fn aom_set_worker_interface(
    winterface: *const AVxWorkerInterface,
) -> i32 {
    if winterface.is_null()
        || ((*winterface).init).is_none()
        || ((*winterface).reset).is_none()
        || ((*winterface).sync).is_none()
        || ((*winterface).launch).is_none()
        || ((*winterface).execute).is_none()
        || ((*winterface).end).is_none()
    {
        return 0;
    }
    g_worker_interface = *winterface;
    return 1;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_get_worker_interface"
)]
pub extern "C-unwind" fn aom_get_worker_interface() -> *const AVxWorkerInterface {
    return &raw mut g_worker_interface;
}

extern "C" {
    #[cfg(unix)]
    fn pthread_create(
        thread: *mut pthread_t,
        attributes: *const pthread_attr_t,
        start: Option<
            unsafe extern "C-unwind" fn(*mut core::ffi::c_void) -> *mut core::ffi::c_void,
        >,
        argument: *mut core::ffi::c_void,
    ) -> i32;
    #[cfg(unix)]
    fn pthread_join(thread: pthread_t, result: *mut *mut core::ffi::c_void) -> i32;
    #[cfg(target_os = "linux")]
    fn pthread_self() -> pthread_t;
    #[cfg(unix)]
    fn pthread_attr_init(attributes: *mut pthread_attr_t) -> i32;
    #[cfg(unix)]
    fn pthread_attr_destroy(attributes: *mut pthread_attr_t) -> i32;
    #[cfg(unix)]
    fn pthread_attr_getstacksize(attributes: *const pthread_attr_t, size: *mut usize) -> i32;
    #[cfg(unix)]
    fn pthread_attr_setstacksize(attributes: *mut pthread_attr_t, size: usize) -> i32;
    #[cfg(target_os = "macos")]
    fn pthread_setname_np(name: *const core::ffi::c_char) -> i32;
    #[cfg(target_os = "linux")]
    fn pthread_setname_np(thread: pthread_t, name: *const core::ffi::c_char) -> i32;
}
