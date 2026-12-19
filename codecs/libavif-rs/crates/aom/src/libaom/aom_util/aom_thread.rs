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

// Mechanically translated from upstream/aom/aom_util/aom_thread.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.
use crate::platform::{sync_op, SyncOp};
extern "C-unwind" {
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_calloc")]
    fn aom_calloc(num: size_t, size: size_t) -> *mut core::ffi::c_void;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_free")]
    fn aom_free(memblk: *mut core::ffi::c_void);
}
#[cfg(target_os = "macos")]
#[repr(C)]
pub struct ferrisma_pthread([u8; 0], core::marker::PhantomData<(*mut u8, core::marker::PhantomPinned)>);
pub type size_t = usize;
pub type pthread_t = crate::platform::pthread_t;
pub type pthread_mutex_t = crate::platform::pthread_mutex_t;
pub type pthread_cond_t = crate::platform::pthread_cond_t;
pub type pthread_attr_t = crate::platform::pthread_attr_t;
pub type pthread_mutexattr_t = crate::platform::pthread_mutexattr_t;
pub type pthread_condattr_t = crate::platform::pthread_condattr_t;
pub type AVxWorkerStatus = core::ffi::c_uint;
pub const AVX_WORKER_STATUS_WORKING: AVxWorkerStatus = 2;
pub const AVX_WORKER_STATUS_OK: AVxWorkerStatus = 1;
pub const AVX_WORKER_STATUS_NOT_OK: AVxWorkerStatus = 0;
pub type AVxWorkerHook = Option<
    unsafe extern "C-unwind" fn(
        *mut core::ffi::c_void,
        *mut core::ffi::c_void,
    ) -> core::ffi::c_int,
>;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AVxWorkerImpl {
    pub mutex_: pthread_mutex_t,
    pub condition_: pthread_cond_t,
    pub thread_: pthread_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AVxWorker {
    pub impl_: *mut AVxWorkerImpl,
    pub status_: AVxWorkerStatus,
    pub thread_name: *const core::ffi::c_char,
    pub hook: AVxWorkerHook,
    pub data1: *mut core::ffi::c_void,
    pub data2: *mut core::ffi::c_void,
    pub had_error: core::ffi::c_int,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AVxWorkerInterface {
    pub init: Option<unsafe extern "C-unwind" fn(*mut AVxWorker) -> ()>,
    pub reset: Option<unsafe extern "C-unwind" fn(*mut AVxWorker) -> core::ffi::c_int>,
    pub sync: Option<unsafe extern "C-unwind" fn(*mut AVxWorker) -> core::ffi::c_int>,
    pub launch: Option<unsafe extern "C-unwind" fn(*mut AVxWorker) -> ()>,
    pub execute: Option<unsafe extern "C-unwind" fn(*mut AVxWorker) -> ()>,
    pub end: Option<unsafe extern "C-unwind" fn(*mut AVxWorker) -> ()>,
}
pub const NULL: *mut core::ffi::c_void = 0 as *mut core::ffi::c_void;
pub const THREAD_EXIT_SUCCESS: *mut core::ffi::c_void = NULL;
unsafe extern "C-unwind" fn thread_loop(
    mut ptr: *mut core::ffi::c_void,
) -> *mut core::ffi::c_void {
    let worker: *mut AVxWorker = ptr as *mut AVxWorker;
    #[cfg(target_os = "macos")]
    if !((*worker).thread_name).is_null() {
        let mut thread_name: [core::ffi::c_char; 64] = [0; 64];
        strncpy(
            thread_name.as_mut_ptr(),
            (*worker).thread_name,
            (::core::mem::size_of::<[core::ffi::c_char; 64]>() as size_t)
                .wrapping_sub(1 as size_t),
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
            (::core::mem::size_of::<[core::ffi::c_char; 16]>() as size_t)
                .wrapping_sub(1 as size_t),
        );
        thread_name[(::core::mem::size_of::<[core::ffi::c_char; 16]>() as usize)
            .wrapping_sub(1 as usize) as usize] = '\0' as i32 as core::ffi::c_char;
        pthread_setname_np(pthread_self(), thread_name.as_mut_ptr());
    }
    sync_op(SyncOp::MutexLock(&raw mut (*(*worker).impl_).mutex_));
    loop {
        while (*worker).status_ as core::ffi::c_uint
            == AVX_WORKER_STATUS_OK as core::ffi::c_int as core::ffi::c_uint
        {
            sync_op(SyncOp::CondWait(
                &raw mut (*(*worker).impl_).condition_,
                &raw mut (*(*worker).impl_).mutex_,
            ));
        }
        if (*worker).status_ as core::ffi::c_uint
            == AVX_WORKER_STATUS_WORKING as core::ffi::c_int as core::ffi::c_uint
        {
            sync_op(SyncOp::MutexUnlock(&raw mut (*(*worker).impl_).mutex_));
            #[cfg(target_os = "windows")]
            if let Err(payload) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe { execute(worker) })) {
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
            if cfg!(debug_assertions) as core::ffi::c_int != 0
                && !((*worker).status_ as core::ffi::c_uint
                    == AVX_WORKER_STATUS_WORKING as core::ffi::c_int
                        as core::ffi::c_uint)
            {
                crate::platform::ferrisma_assert_fail(
                    b"worker->status_ == AVX_WORKER_STATUS_WORKING\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/aom_util/aom_thread.c\0" as *const u8
                        as *const core::ffi::c_char,
                    86 as core::ffi::c_uint,
                    (::core::mem::transmute::<
                        [u8; 12],
                        [core::ffi::c_char; 12],
                    >(*b"thread_loop\0"))
                        .as_ptr(),
                );
            } else {};
            (*worker).status_ = AVX_WORKER_STATUS_OK;
            sync_op(SyncOp::CondSignal(&raw mut (*(*worker).impl_).condition_));
        } else {
            if cfg!(debug_assertions) as core::ffi::c_int != 0
                && !((*worker).status_ as core::ffi::c_uint
                    == AVX_WORKER_STATUS_NOT_OK as core::ffi::c_int as core::ffi::c_uint)
            {
                crate::platform::ferrisma_assert_fail(
                    b"worker->status_ == AVX_WORKER_STATUS_NOT_OK\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/aom_util/aom_thread.c\0" as *const u8
                        as *const core::ffi::c_char,
                    91 as core::ffi::c_uint,
                    (::core::mem::transmute::<
                        [u8; 12],
                        [core::ffi::c_char; 12],
                    >(*b"thread_loop\0"))
                        .as_ptr(),
                );
            } else {};
            break;
        }
    }
    sync_op(SyncOp::MutexUnlock(&raw mut (*(*worker).impl_).mutex_));
    return THREAD_EXIT_SUCCESS;
}
unsafe extern "C-unwind" fn change_state(
    worker: *mut AVxWorker,
    mut new_status: AVxWorkerStatus,
) {
    if ((*worker).impl_).is_null() {
        return;
    }
    sync_op(SyncOp::MutexLock(&raw mut (*(*worker).impl_).mutex_));
    if (*worker).status_ as core::ffi::c_uint
        >= AVX_WORKER_STATUS_OK as core::ffi::c_int as core::ffi::c_uint
    {
        while (*worker).status_ as core::ffi::c_uint
            == AVX_WORKER_STATUS_WORKING as core::ffi::c_int as core::ffi::c_uint
        {
            sync_op(SyncOp::CondWait(
                &raw mut (*(*worker).impl_).condition_,
                &raw mut (*(*worker).impl_).mutex_,
            ));
        }
        if (*worker).status_ as core::ffi::c_uint
            == AVX_WORKER_STATUS_OK as core::ffi::c_int as core::ffi::c_uint
            && new_status as core::ffi::c_uint
                != AVX_WORKER_STATUS_OK as core::ffi::c_int as core::ffi::c_uint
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
        0 as core::ffi::c_int,
        ::core::mem::size_of::<AVxWorker>() as size_t,
    );
    (*worker).status_ = AVX_WORKER_STATUS_NOT_OK;
}
unsafe extern "C-unwind" fn sync(worker: *mut AVxWorker) -> core::ffi::c_int {
    change_state(worker, AVX_WORKER_STATUS_OK);
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !((*worker).status_ as core::ffi::c_uint
            <= AVX_WORKER_STATUS_OK as core::ffi::c_int as core::ffi::c_uint)
    {
        crate::platform::ferrisma_assert_fail(
            b"worker->status_ <= AVX_WORKER_STATUS_OK\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/aom_util/aom_thread.c\0" as *const u8
                as *const core::ffi::c_char,
            134 as core::ffi::c_uint,
            (::core::mem::transmute::<[u8; 5], [core::ffi::c_char; 5]>(*b"sync\0"))
                .as_ptr(),
        );
    } else {};
    return ((*worker).had_error == 0) as core::ffi::c_int;
}
unsafe extern "C-unwind" fn reset(worker: *mut AVxWorker) -> core::ffi::c_int {
    let mut kMinStackSize: size_t = 0;
    let mut stacksize: size_t = 0;
    let mut attr: pthread_attr_t = core::mem::zeroed();
    let mut current_block: u64;
    let mut ok: core::ffi::c_int = 1 as core::ffi::c_int;
    if ((*worker).status_ as core::ffi::c_uint)
        < AVX_WORKER_STATUS_OK as core::ffi::c_int as core::ffi::c_uint
        && !((*worker).impl_).is_null()
    {
        return 0 as core::ffi::c_int;
    }
    (*worker).had_error = 0 as core::ffi::c_int;
    if ((*worker).status_ as core::ffi::c_uint)
        < AVX_WORKER_STATUS_OK as core::ffi::c_int as core::ffi::c_uint
    {
        (*worker).impl_ = aom_calloc(
            1 as size_t,
            ::core::mem::size_of::<AVxWorkerImpl>() as size_t,
        ) as *mut AVxWorkerImpl;
        if ((*worker).impl_).is_null() {
            return 0 as core::ffi::c_int;
        }
        if sync_op(SyncOp::MutexInit(&raw mut (*(*worker).impl_).mutex_, core::ptr::null())) != 0 {
            current_block = 0;
        } else if sync_op(SyncOp::CondInit(&raw mut (*(*worker).impl_).condition_, core::ptr::null())) != 0 {
            sync_op(SyncOp::MutexDestroy(&raw mut (*(*worker).impl_).mutex_));
            current_block = 0;
        } else {
            #[cfg(unix)]
            {
                attr = core::mem::zeroed();
                if pthread_attr_init(&raw mut attr) != 0 {
                    current_block = 1;
                } else {
                    kMinStackSize = (256 as core::ffi::c_int * 1024 as core::ffi::c_int) as size_t;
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
                            Some(thread_loop as unsafe extern "C-unwind" fn(*mut core::ffi::c_void) -> *mut core::ffi::c_void),
                            worker as *mut core::ffi::c_void,
                        ) == 0) as core::ffi::c_int;
                        if ok != 0 { (*worker).status_ = AVX_WORKER_STATUS_OK; }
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
                ok = match std::thread::Builder::new().spawn(move || unsafe { thread_loop(worker_addr as *mut core::ffi::c_void) as usize }) {
                    Ok(handle) => { (*(*worker).impl_).thread_ = Box::into_raw(Box::new(handle)).cast::<core::ffi::c_void>(); (*worker).status_ = AVX_WORKER_STATUS_OK; 1 }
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
                return 0 as core::ffi::c_int;
            }
        }
    } else if (*worker).status_ as core::ffi::c_uint
        > AVX_WORKER_STATUS_OK as core::ffi::c_int as core::ffi::c_uint
    {
        ok = sync(worker);
    }
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !(ok == 0
            || (*worker).status_ as core::ffi::c_uint
                == AVX_WORKER_STATUS_OK as core::ffi::c_int as core::ffi::c_uint)
    {
        crate::platform::ferrisma_assert_fail(
            b"!ok || (worker->status_ == AVX_WORKER_STATUS_OK)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/aom_util/aom_thread.c\0" as *const u8
                as *const core::ffi::c_char,
            193 as core::ffi::c_uint,
            (::core::mem::transmute::<[u8; 6], [core::ffi::c_char; 6]>(*b"reset\0"))
                .as_ptr(),
        );
    } else {};
    return ok;
}
unsafe extern "C-unwind" fn execute(worker: *mut AVxWorker) {
    if ((*worker).hook).is_some() {
        (*worker).had_error
            |= (((*worker).hook)
                .expect("non-null function pointer")((*worker).data1, (*worker).data2)
                == 0) as core::ffi::c_int;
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
            let handle = Box::from_raw((*(*worker).impl_).thread_.cast::<std::thread::JoinHandle<usize>>());
            (*(*worker).impl_).thread_ = core::ptr::null_mut();
            handle.join()
        } else { Ok(0) };
        sync_op(SyncOp::MutexDestroy(&raw mut (*(*worker).impl_).mutex_));
        sync_op(SyncOp::CondDestroy(&raw mut (*(*worker).impl_).condition_));
        aom_free((*worker).impl_ as *mut core::ffi::c_void);
        (*worker).impl_ = 0 as *mut AVxWorkerImpl;
        #[cfg(target_os = "windows")]
        if let Err(payload) = join_result { std::panic::resume_unwind(payload); }
    }
    if cfg!(debug_assertions) as core::ffi::c_int != 0
        && !((*worker).status_ as core::ffi::c_uint
            == AVX_WORKER_STATUS_NOT_OK as core::ffi::c_int as core::ffi::c_uint)
    {
        crate::platform::ferrisma_assert_fail(
            b"worker->status_ == AVX_WORKER_STATUS_NOT_OK\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/aom_util/aom_thread.c\0" as *const u8
                as *const core::ffi::c_char,
            225 as core::ffi::c_uint,
            (::core::mem::transmute::<[u8; 4], [core::ffi::c_char; 4]>(*b"end\0"))
                .as_ptr(),
        );
    } else {};
}
static mut g_worker_interface: AVxWorkerInterface = unsafe {
    {
        let mut init = AVxWorkerInterface {
            init: Some(init as unsafe extern "C-unwind" fn(*mut AVxWorker) -> ()),
            reset: Some(
                reset as unsafe extern "C-unwind" fn(*mut AVxWorker) -> core::ffi::c_int,
            ),
            sync: Some(sync as unsafe extern "C-unwind" fn(*mut AVxWorker) -> core::ffi::c_int),
            launch: Some(launch as unsafe extern "C-unwind" fn(*mut AVxWorker) -> ()),
            execute: Some(execute as unsafe extern "C-unwind" fn(*mut AVxWorker) -> ()),
            end: Some(end as unsafe extern "C-unwind" fn(*mut AVxWorker) -> ()),
        };
        init
    }
};
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_set_worker_interface")]
pub unsafe extern "C-unwind" fn aom_set_worker_interface(
    winterface: *const AVxWorkerInterface,
) -> core::ffi::c_int {
    if winterface.is_null() || ((*winterface).init).is_none()
        || ((*winterface).reset).is_none() || ((*winterface).sync).is_none()
        || ((*winterface).launch).is_none() || ((*winterface).execute).is_none()
        || ((*winterface).end).is_none()
    {
        return 0 as core::ffi::c_int;
    }
    g_worker_interface = *winterface;
    return 1 as core::ffi::c_int;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_get_worker_interface")]
pub unsafe extern "C-unwind" fn aom_get_worker_interface() -> *const AVxWorkerInterface {
    return &raw mut g_worker_interface;
}

extern "C" {
    fn memset(
        destination: *mut core::ffi::c_void,
        value: core::ffi::c_int,
        size: size_t,
    ) -> *mut core::ffi::c_void;
    #[cfg(unix)]
    fn strncpy(
        destination: *mut core::ffi::c_char,
        source: *const core::ffi::c_char,
        size: size_t,
    ) -> *mut core::ffi::c_char;
    #[cfg(unix)]
    fn pthread_create(
        thread: *mut pthread_t,
        attributes: *const pthread_attr_t,
        start: Option<
            unsafe extern "C-unwind" fn(*mut core::ffi::c_void) -> *mut core::ffi::c_void,
        >,
        argument: *mut core::ffi::c_void,
    ) -> core::ffi::c_int;
    #[cfg(unix)]
    fn pthread_join(
        thread: pthread_t,
        result: *mut *mut core::ffi::c_void,
    ) -> core::ffi::c_int;
    #[cfg(target_os = "linux")]
    fn pthread_self() -> pthread_t;
    #[cfg(unix)]
    fn pthread_attr_init(attributes: *mut pthread_attr_t) -> core::ffi::c_int;
    #[cfg(unix)]
    fn pthread_attr_destroy(attributes: *mut pthread_attr_t) -> core::ffi::c_int;
    #[cfg(unix)]
    fn pthread_attr_getstacksize(
        attributes: *const pthread_attr_t,
        size: *mut size_t,
    ) -> core::ffi::c_int;
    #[cfg(unix)]
    fn pthread_attr_setstacksize(
        attributes: *mut pthread_attr_t,
        size: size_t,
    ) -> core::ffi::c_int;
    #[cfg(target_os = "macos")]
    fn pthread_setname_np(name: *const core::ffi::c_char) -> core::ffi::c_int;
    #[cfg(target_os = "linux")]
    fn pthread_setname_np(
        thread: pthread_t,
        name: *const core::ffi::c_char,
    ) -> core::ffi::c_int;
}
