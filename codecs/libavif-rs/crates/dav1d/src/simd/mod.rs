//! Kernels rebuilt from dav1d's assembly with `core::arch` intrinsics
//! (engine ADR-0044 D2; libavif-rs ADR 0062).
//!
//! dav1d 1.5.4 has its DSP kernels only in assembly. The translation is made
//! with `-Denable_asm=false`, so its `*_dsp_init` functions assign the C
//! kernels and `dav1d_init_cpu` reports nothing. The owned units differ from it
//! in two places: `dav1d_init_cpu` stores the flags of `cpu::dav1d_get_cpu_flags_native`,
//! and each enabled `dav1d_<family>_dsp_init_<bpc>` calls the matching
//! `<family>_dsp_init_<arch>_<bpc>` here where the original calls its
//! `*_dsp_init_arm/_x86`. The C kernels stay selectable with
//! `dav1d_set_cpu_flags_mask(0)`.
//!
//! Layout below `simd/`: `arm64/<file>.rs` rebuilds `src/arm/64/<file>.S`,
//! `arm/<family>.rs` the init header `src/arm/<family>.h`. The original keeps
//! its x86 headers and assembly in one directory (`src/x86/`); here
//! `x86/<family>.rs` is the header `src/x86/<family>.h` and
//! `x86_64/<file>.rs` rebuilds `src/x86/<file>.asm` in its x86-64 form.
//!
//! Two families are not rebuilt from the assembly but written from the
//! algorithm on the portable vector types of `fearless_simd` (ADR 0062,
//! "Kernels written from the algorithm"): CDEF (`cdef_tmpl.c`) and the
//! inverse transforms (`itx_tmpl.c`, `itx_1d.c`), one implementation for
//! NEON and AVX2, in the crate `libavif-dav1d-kernels`. `cdef/` and `itx/`
//! hold their installation and tests; the init mirrors `arm/<family>.rs`
//! and `x86/<family>.rs` install them in the slots where the original
//! assigns its assembly.
//!
//! # SIMD dispatch boundary contract
//!
//! Every crossing from the `#![forbid(unsafe_code)]` decoder core into
//! architecture-specific intrinsics passes through one of four narrow,
//! documented boundaries:
//!
//! 1. **CPU capability probing ([`cpu`]):** `dav1d_get_cpu_flags_native()`
//!    reports only baseline NEON on AArch64 and CPUID+XCR0-confirmed
//!    SSE2/SSSE3/SSE4.1/AVX2 on x86-64 (or `0` under `--cfg dav1d_portable`),
//!    further masked by `dav1d_set_cpu_flags_mask`. AVX-512, SVE, DotProd,
//!    and I8MM are never dispatched (ADR-0041).
//! 2. **DSP table initialization (`arm/*` and `x86/*`):** Each
//!    `dav1d_<family>_dsp_init_{8,16}bpc` populates scalar C-ABI shims first
//!    and then calls `<family>_dsp_init_{arm,x86}_{8,16}bpc`, which only
//!    installs SIMD function pointers whose required CPU feature flags are
//!    confirmed by `dav1d_get_cpu_flags()` (and, for `fearless_simd` CDEF/ITX
//!    kernels in `cdef/` and `itx/`, also confirmed by `ferrisma-dav1d-kernels`).
//! 3. **Entropy decoding ([`Msac`] and `msac`):** Safe decoding modules hold
//!    a lifetime-bound [`Msac<'a>`] guaranteeing live `buf_pos..buf_end` and
//!    normalized `rng` (`0x8000..=0xffff`). Each `simd::msac::dav1d_msac_decode_*`
//!    wrapper enforces `n_symbols` range, fixed-size `&mut [u16; N]` CDF width,
//!    `f <= 32768` / `cdf[0] <= 32768` probability bounds, and `cnt` in `-15..0`
//!    before crossing into the NEON/SSE2/AVX2 kernels.
//! 4. **Intra-prediction edge padding ([`copy_edge`]):** Guards rebuilt vector
//!    loads against reading past the caller's `edge[257]` array by copying the
//!    C-readable range `[from..=to]` into a zeroed local buffer.
#![allow(clippy::all)]

pub mod cpu;

#[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
pub mod cdef;

#[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
pub mod itx;

/// Not in the original: copies the pixels `topleft[from..=to]` of an intra prediction edge into `buf`, at the
/// same offsets from `buf[at]`, and returns the copy's `topleft`. `buf` is zero-initialized by the caller.
///
/// The rebuilt kernels load whole vectors around the edge, beyond the pixels the C kernel reads and, for some
/// block sizes, beyond the array the caller's pointer belongs to (the decoder's `edge[257]`, with `topleft` at
/// index 128, or at 32 for inter-intra prediction). The values of those pixels never reach the output, so a
/// kernel that can read outside the array runs on such a copy: `from..=to` is what the C kernel reads, and `buf`
/// is large enough for every load the kernel makes around `buf[at]`.
///
/// # Safety
/// `topleft[from..=to]` must be readable and disjoint from `buf`. Panics if
/// `[from..=to]` around `at` does not fit into `buf`.
#[inline(always)]
#[warn(unsafe_op_in_unsafe_fn)]
pub(crate) unsafe fn copy_edge<P: Copy, const N: usize>(
    buf: &mut [P; N],
    at: usize,
    topleft: *const P,
    from: isize,
    to: isize,
) -> *const P {
    let start = at
        .checked_add_signed(from)
        .expect("edge copy starts before the buffer");
    let len = (to - from + 1) as usize;
    // SAFETY: caller guarantees `topleft[from..=to]` (`len` samples) is readable and
    // disjoint from `buf`; `buf[start..start + len]` is bounds-checked by indexing,
    // and `at <= N` keeps `buf.as_mut_ptr().add(at)` in bounds.
    unsafe {
        buf[start..start + len].copy_from_slice(core::slice::from_raw_parts(topleft.offset(from), len));
        buf.as_mut_ptr().add(at)
    }
}

#[cfg(target_arch = "aarch64")]
pub mod arm64 {
    pub mod ipred;
    pub mod ipred16;
    pub mod loopfilter;
    pub mod loopfilter16;
    pub mod looprestoration;
    pub mod looprestoration16;
    pub mod looprestoration_common;
    pub mod looprestoration_tmpl;
    pub mod msac;
    pub mod util;
}

#[cfg(target_arch = "aarch64")]
pub mod arm {
    pub mod cdef;
    pub mod ipred;
    pub mod itx;
    pub mod loopfilter;
    pub mod looprestoration;
    pub mod msac;
}

#[cfg(target_arch = "x86_64")]
pub mod x86_64 {
    pub mod ipred16_avx2;
    pub mod ipred_avx2;
    pub mod loopfilter16_avx2;
    pub mod loopfilter_avx2;
    pub mod msac;
}

#[cfg(target_arch = "x86_64")]
pub mod x86 {
    pub mod cdef;
    pub mod ipred;
    pub mod itx;
    pub mod loopfilter;
    pub mod msac;
}

#[cfg(target_arch = "aarch64")]
pub(crate) use arm::msac;
#[cfg(target_arch = "x86_64")]
pub(crate) use x86::msac;

/// Borrowed, initialized [`crate::types::MsacContext`] whose backing buffer
/// `buf_pos..buf_end` is guaranteed readable for `'a`.
///
/// Isolates the narrow `unsafe` boundary into `simd::{arm,x86}::msac` kernels
/// and raw `buf_pos..buf_end` reads so `common/{msac,symbol_reader,coefs}.rs`
/// stay `#![forbid(unsafe_code)]`.
#[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
pub(crate) struct Msac<'a> {
    ctx: &'a mut crate::types::MsacContext,
}

#[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
impl<'a> Msac<'a> {
    /// Wraps an already-initialized [`crate::types::MsacContext`].
    ///
    /// # Safety
    /// `ctx` must have been initialized by `dav1d_msac_init`, and the slice
    /// `ctx.buf_pos..ctx.buf_end` must remain readable for the entire lifetime `'a`.
    #[inline(always)]
    pub(crate) unsafe fn from_raw(ctx: &'a mut crate::types::MsacContext) -> Self {
        Self { ctx }
    }

    /// Initializes `ctx` over `data` and returns a safe lifetime-bound reader.
    #[inline(always)]
    pub(crate) fn init(
        ctx: &'a mut crate::types::MsacContext,
        data: &'a [u8],
        disable_cdf_update: bool,
    ) -> Self {
        crate::common::msac::dav1d_msac_init(ctx, data, disable_cdf_update);
        Self { ctx }
    }

    #[inline(always)]
    pub(crate) fn dif(&self) -> crate::types::ec_win {
        self.ctx.dif
    }

    #[inline(always)]
    pub(crate) fn rng(&self) -> u32 {
        self.ctx.rng
    }

    #[inline(always)]
    pub(crate) fn cnt(&self) -> i32 {
        self.ctx.cnt
    }

    #[inline(always)]
    pub(crate) fn allow_update_cdf(&self) -> bool {
        self.ctx.allow_update_cdf != 0
    }

    #[inline(always)]
    pub(crate) fn state(&self) -> (u64, u32, u32, bool) {
        (
            self.ctx.dif as u64,
            self.ctx.rng,
            self.ctx.cnt as u32,
            self.ctx.allow_update_cdf != 0,
        )
    }

    /// Stores the entropy decoder state back into the underlying context.
    ///
    /// Asserts that `range` is normalized (`0x8000..=0xffff`) so subsequent
    /// SIMD and scalar calls never observe `rng == 0` or an out-of-range shift.
    #[inline(always)]
    pub(crate) fn store_state(&mut self, window: u64, range: u32, count: u32) {
        assert!(
            (0x8000..=0xffff).contains(&range),
            "MSAC range {range:#x} out of normalized 0x8000..=0xffff bounds"
        );
        self.ctx.dif = window as usize;
        self.ctx.rng = range;
        self.ctx.cnt = count as i32;
    }

    /// Stores the normalized entropy decoder state produced by `ctx_norm`.
    ///
    /// Asserts that `rng` is normalized (`0x8000..=0xffff`) so subsequent
    /// SIMD and scalar calls never observe `rng == 0` or an out-of-range shift.
    #[inline(always)]
    pub(crate) fn set_norm_state(&mut self, dif: crate::types::ec_win, rng: u32, cnt: i32) {
        assert!(
            (0x8000..=0xffff).contains(&rng),
            "MSAC range {rng:#x} out of normalized 0x8000..=0xffff bounds"
        );
        self.ctx.dif = dif;
        self.ctx.rng = rng;
        self.ctx.cnt = cnt;
    }

    #[inline(always)]
    pub(crate) fn ctx_refill(&mut self) {
        assert!(
            (-15..0).contains(&self.ctx.cnt),
            "MSAC ctx_refill count {} out of -15..0 bounds",
            self.ctx.cnt
        );
        // SAFETY: `Msac<'a>` guarantees `buf_pos <= buf_end` and `buf_pos..buf_end`
        // is readable for `'a`, and `cnt` in `-15..0` keeps the bit shift in `41..=55`.
        let mut slice = unsafe {
            let len = self.ctx.buf_end.offset_from(self.ctx.buf_pos) as usize;
            core::slice::from_raw_parts(self.ctx.buf_pos, len)
        };
        crate::common::msac::ctx_refill_slice(&mut self.ctx.dif, &mut self.ctx.cnt, &mut slice);
        self.ctx.buf_pos = self.ctx.buf_end.wrapping_sub(slice.len());
    }

    #[inline(always)]
    pub(crate) fn refill_state(&mut self, count: u32, window: u64) -> (u32, u64) {
        msac::refill(self, count, window)
    }

    #[inline(always)]
    pub(super) fn as_mut_ptr(&mut self) -> *mut crate::types::MsacContext {
        self.ctx
    }

    #[cfg(test)]
    pub(crate) fn debug_state(&self) -> (*const u8, crate::types::ec_win, u32, i32) {
        (self.ctx.buf_pos, self.ctx.dif, self.ctx.rng, self.ctx.cnt)
    }
}

#[cfg(all(test, any(target_arch = "aarch64", target_arch = "x86_64")))]
mod msac_bounds_tests {
    use super::{msac, Msac};
    use crate::types::MsacContext;

    #[test]
    #[should_panic]
    fn adapt4_panics_on_zero_n_symbols() {
        let buf = [0u8; 16];
        let mut ctx = MsacContext::ZEROED;
        let mut m = Msac::init(&mut ctx, &buf, false);
        let mut cdf = [16384, 8192, 4096, 0];
        let _ = msac::dav1d_msac_decode_symbol_adapt4(&mut m, &mut cdf, 0);
    }

    #[test]
    #[should_panic]
    fn adapt4_panics_on_too_large_n_symbols() {
        let buf = [0u8; 16];
        let mut ctx = MsacContext::ZEROED;
        let mut m = Msac::init(&mut ctx, &buf, false);
        let mut cdf = [16384, 8192, 4096, 0];
        let _ = msac::dav1d_msac_decode_symbol_adapt4(&mut m, &mut cdf, 4);
    }

    #[test]
    #[should_panic]
    fn adapt8_panics_on_too_large_n_symbols() {
        let buf = [0u8; 16];
        let mut ctx = MsacContext::ZEROED;
        let mut m = Msac::init(&mut ctx, &buf, false);
        let mut cdf = [0u16; 8];
        let _ = msac::dav1d_msac_decode_symbol_adapt8(&mut m, &mut cdf, 8);
    }

    #[test]
    #[should_panic]
    fn adapt16_panics_on_too_small_n_symbols() {
        let buf = [0u8; 16];
        let mut ctx = MsacContext::ZEROED;
        let mut m = Msac::init(&mut ctx, &buf, false);
        let mut cdf = [0u16; 16];
        let _ = msac::dav1d_msac_decode_symbol_adapt16(&mut m, &mut cdf, 2);
    }

    #[test]
    #[should_panic]
    fn adapt16_panics_on_too_large_n_symbols() {
        let buf = [0u8; 16];
        let mut ctx = MsacContext::ZEROED;
        let mut m = Msac::init(&mut ctx, &buf, false);
        let mut cdf = [0u16; 16];
        let _ = msac::dav1d_msac_decode_symbol_adapt16(&mut m, &mut cdf, 16);
    }

    #[test]
    #[should_panic]
    fn refill_panics_on_non_negative_count() {
        let buf = [0u8; 16];
        let mut ctx = MsacContext::ZEROED;
        let mut m = Msac::init(&mut ctx, &buf, false);
        let _ = m.refill_state(0, 0);
    }

    #[test]
    #[should_panic]
    fn refill_panics_on_count_below_minus_15() {
        let buf = [0u8; 16];
        let mut ctx = MsacContext::ZEROED;
        let mut m = Msac::init(&mut ctx, &buf, false);
        let _ = m.refill_state((-16i32) as u32, 0);
    }

    #[test]
    #[should_panic]
    fn store_state_panics_on_zero_range() {
        let buf = [0u8; 16];
        let mut ctx = MsacContext::ZEROED;
        let mut m = Msac::init(&mut ctx, &buf, false);
        m.store_state(0, 0, 0);
    }

    #[test]
    #[should_panic]
    fn set_norm_state_panics_on_unnormalized_range() {
        let buf = [0u8; 16];
        let mut ctx = MsacContext::ZEROED;
        let mut m = Msac::init(&mut ctx, &buf, false);
        m.set_norm_state(0, 0x7fff, 0);
    }

    #[test]
    #[should_panic]
    fn bool_panics_on_probability_above_32768() {
        let buf = [0u8; 16];
        let mut ctx = MsacContext::ZEROED;
        let mut m = Msac::init(&mut ctx, &buf, false);
        let _ = msac::dav1d_msac_decode_bool(&mut m, 32769);
    }

    #[test]
    #[should_panic]
    fn bool_c_panics_on_probability_above_32768() {
        let buf = [0u8; 16];
        let mut ctx = MsacContext::ZEROED;
        let mut m = Msac::init(&mut ctx, &buf, false);
        let _ = crate::common::msac::dav1d_msac_decode_bool_c(&mut m, 0x10000);
    }

    #[test]
    #[should_panic]
    fn bool_adapt_panics_on_probability_above_32768() {
        let buf = [0u8; 16];
        let mut ctx = MsacContext::ZEROED;
        let mut m = Msac::init(&mut ctx, &buf, false);
        let mut cdf = [32769, 0];
        let _ = msac::dav1d_msac_decode_bool_adapt(&mut m, &mut cdf);
    }

    #[test]
    fn bool_accepts_boundary_probabilities_0_and_32768() {
        let buf = [0x5au8; 32];
        for f in [0u32, 32768u32] {
            let mut ctx_simd = MsacContext::ZEROED;
            let mut ctx_c = MsacContext::ZEROED;
            let mut m_simd = Msac::init(&mut ctx_simd, &buf, false);
            let mut m_c = Msac::init(&mut ctx_c, &buf, false);
            for _ in 0..8 {
                let b_simd = msac::dav1d_msac_decode_bool(&mut m_simd, f);
                let b_c = crate::common::msac::dav1d_msac_decode_bool_c(&mut m_c, f);
                assert_eq!(b_simd, b_c);
                assert!((0x8000..=0xffff).contains(&m_simd.rng()));
                assert_eq!(m_simd.rng(), m_c.rng());
                assert_eq!(m_simd.cnt(), m_c.cnt());
            }
        }
    }
}

#[cfg(all(test, any(target_arch = "aarch64", target_arch = "x86_64")))]
mod loopfilter_tests;

/// Test support for the edge contract of the intra prediction kernels (`copy_edge`): the slots run with the edge
/// array placed against memory that faults on access.
#[cfg(test)]
pub(crate) mod edge_test {
    use core::ffi::c_int;

    // `enum IntraPredMode` (src/levels.h): the slots `intra_pred` has.
    const DC_PRED: usize = 0;
    const VERT_PRED: usize = 1;
    const HOR_PRED: usize = 2;
    const Z1_PRED: usize = 6;
    const Z2_PRED: usize = 7;
    const Z3_PRED: usize = 8;
    const SMOOTH_PRED: usize = 9;
    const FILTER_PRED: usize = 13;

    /// The block sizes of the intra prediction slots (the transform sizes).
    const SIZES: [(c_int, c_int); 19] = [
        (4, 4),
        (4, 8),
        (4, 16),
        (8, 4),
        (8, 8),
        (8, 16),
        (8, 32),
        (16, 4),
        (16, 8),
        (16, 16),
        (16, 32),
        (16, 64),
        (32, 8),
        (32, 16),
        (32, 32),
        (32, 64),
        (64, 16),
        (64, 32),
        (64, 64),
    ];

    /// One page of readable and writable memory between two pages without access.
    struct Guarded {
        base: *mut u8,
        page: usize,
    }

    impl Guarded {
        fn new() -> Self {
            #[cfg(unix)]
            // SAFETY: an anonymous private mapping of three pages; the outer two lose all access.
            unsafe {
                let page = libc::sysconf(libc::_SC_PAGESIZE) as usize;
                let base = libc::mmap(
                    core::ptr::null_mut(),
                    3 * page,
                    libc::PROT_READ | libc::PROT_WRITE,
                    libc::MAP_PRIVATE | libc::MAP_ANON,
                    -1,
                    0,
                );
                assert_ne!(base, libc::MAP_FAILED);
                assert_eq!(libc::mprotect(base, page, libc::PROT_NONE), 0);
                assert_eq!(
                    libc::mprotect(base.cast::<u8>().add(2 * page).cast(), page, libc::PROT_NONE),
                    0
                );
                Self {
                    base: base.cast(),
                    page,
                }
            }
            #[cfg(target_os = "windows")]
            // SAFETY: reserve and commit three virtual pages; remove access from the outer two.
            unsafe {
                #[repr(C)]
                struct SystemInfo {
                    oem_id_or_arch: u32,
                    page_size: u32,
                    min_app_addr: *mut core::ffi::c_void,
                    max_app_addr: *mut core::ffi::c_void,
                    active_processor_mask: usize,
                    number_of_processors: u32,
                    processor_type: u32,
                    allocation_granularity: u32,
                    processor_level: u16,
                    processor_revision: u16,
                }
                const MEM_COMMIT_RESERVE: u32 = 0x3000;
                const PAGE_NOACCESS: u32 = 0x01;
                const PAGE_READWRITE: u32 = 0x04;
                #[link(name = "kernel32")]
                extern "system" {
                    fn GetSystemInfo(info: *mut SystemInfo);
                    fn VirtualAlloc(
                        addr: *mut core::ffi::c_void,
                        size: usize,
                        alloc_type: u32,
                        protect: u32,
                    ) -> *mut core::ffi::c_void;
                    fn VirtualProtect(
                        addr: *mut core::ffi::c_void,
                        size: usize,
                        new_protect: u32,
                        old_protect: *mut u32,
                    ) -> c_int;
                }
                let mut info = core::mem::MaybeUninit::<SystemInfo>::zeroed();
                GetSystemInfo(info.as_mut_ptr());
                let page = info.assume_init().page_size as usize;
                let base = VirtualAlloc(
                    core::ptr::null_mut(),
                    3 * page,
                    MEM_COMMIT_RESERVE,
                    PAGE_READWRITE,
                );
                assert!(!base.is_null());
                let mut old = 0u32;
                assert_ne!(VirtualProtect(base, page, PAGE_NOACCESS, &mut old), 0);
                assert_ne!(
                    VirtualProtect(
                        base.cast::<u8>().add(2 * page).cast(),
                        page,
                        PAGE_NOACCESS,
                        &mut old
                    ),
                    0
                );
                Self {
                    base: base.cast(),
                    page,
                }
            }
        }
    }

    impl Drop for Guarded {
        fn drop(&mut self) {
            #[cfg(unix)]
            // SAFETY: the mapping of `new`.
            unsafe { libc::munmap(self.base.cast(), 3 * self.page) };
            #[cfg(target_os = "windows")]
            // SAFETY: the allocation of `new`.
            unsafe {
                const MEM_RELEASE: u32 = 0x8000;
                #[link(name = "kernel32")]
                extern "system" {
                    fn VirtualFree(
                        addr: *mut core::ffi::c_void,
                        size: usize,
                        free_type: u32,
                    ) -> c_int;
                }
                let _ = VirtualFree(self.base.cast(), 0, MEM_RELEASE);
            }
        }
    }

    /// Runs every intra prediction slot on every block size with a 257-pixel edge array placed directly after an
    /// inaccessible page and directly before one: with `topleft` at index 128 (intra prediction, all fourteen
    /// modes) and at index 32 (inter-intra prediction: DC, vertical, horizontal and smooth, blocks of at most
    /// 32x32), Z1 to Z3 over their angles with the flag sets 0, 0x400 and 0x600, the filter predictor over its five
    /// filters (blocks of at most 32x32, as the decoder uses it). A load outside the array faults; `slot(port, …)`
    /// calls the kernel under test (`port`) or the C kernel, and where `compare(mode)` holds the two blocks must
    /// be equal.
    ///
    /// `slot(port, mode, dst, stride, topleft, width, height, angle)`; `pixel(v)` makes a pixel of the bit depth
    /// from random bits.
    pub(crate) fn check<P: Copy + PartialEq + core::fmt::Debug>(
        pixel: impl Fn(u32) -> P,
        compare: impl Fn(usize) -> bool,
        slot: impl Fn(bool, usize, *mut P, isize, *const P, c_int, c_int, c_int),
    ) {
        let guarded = Guarded::new();
        let size = 257 * core::mem::size_of::<P>();
        let mut seed = 0x2545_f491u32;
        let mut random = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed
        };
        let mut port = vec![pixel(0); 64 * 64];
        let mut c = vec![pixel(0); 64 * 64];
        let stride = (64 * core::mem::size_of::<P>()) as isize;
        for at_end in [false, true] {
            // SAFETY: inside the readable page.
            let edge = unsafe {
                if at_end {
                    guarded.base.add(2 * guarded.page - size)
                } else {
                    guarded.base.add(guarded.page)
                }
            } as *mut P;
            for i in 0..257 {
                // SAFETY: the 257 pixels of the array.
                unsafe { edge.add(i).write(pixel(random())) };
            }
            for (index, modes) in [
                (128usize, &[0usize, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13][..]),
                (32, &[DC_PRED, VERT_PRED, HOR_PRED, SMOOTH_PRED][..]),
            ] {
                // SAFETY: inside the array.
                let topleft = unsafe { edge.add(index) } as *const P;
                for &(w, h) in &SIZES {
                    for &mode in modes {
                        if (index == 32 || mode == FILTER_PRED) && (w > 32 || h > 32) {
                            continue;
                        }
                        let angles: Vec<c_int> = match mode {
                            Z1_PRED | Z2_PRED | Z3_PRED => {
                                let first = 3 + 90 * (mode - Z1_PRED) as c_int;
                                (0..15)
                                    .flat_map(|i| [0, 0x400, 0x600].map(|flags| (first + 6 * i) | flags))
                                    .collect()
                            }
                            FILTER_PRED => (0..5).collect(),
                            _ => vec![0],
                        };
                        for angle in angles {
                            port.fill(pixel(0));
                            c.fill(pixel(0));
                            slot(true, mode, port.as_mut_ptr(), stride, topleft, w, h, angle);
                            slot(false, mode, c.as_mut_ptr(), stride, topleft, w, h, angle);
                            assert!(
                                !compare(mode) || port == c,
                                "mode {mode} {w}x{h} angle {angle:#x}, topleft at {index}, array at the {} guard",
                                if at_end { "upper" } else { "lower" }
                            );
                        }
                    }
                }
            }
        }
    }
}
