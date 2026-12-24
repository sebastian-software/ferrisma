//! Bit-identity and cross-channel concurrency tests for the rebuilt SIMD
//! loopfilter kernels (`arm64/loopfilter{,16}.rs`, `x86_64/loopfilter{,16}_avx2.rs`).
//!
//! Covers issue #573: in 4:2:0 multi-threaded decoding, `dav1d_create_lf_mask_*`
//! writes chroma levels (`[2]` and `[3]`) concurrently with luma loopfiltering
//! reading `[0]` or `[1]` of the same `lf.level` row. Every SIMD loopfilter
//! must read only byte `+0` of each `[u8; 4]` entry at stride 4 so neighbor
//! channel bytes are neither observed nor raced on.

use core::cell::UnsafeCell;
use core::ffi::c_int;
use core::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::b16::loopfilter_tmpl::dav1d_loop_filter_dsp_init_16bpc;
use crate::b16::types::Dav1dLoopFilterDSPContext as Dsp16;
use crate::types::Av1FilterLUT as Lut16;
use crate::b8::loopfilter_tmpl::dav1d_loop_filter_dsp_init_8bpc;
use crate::b8::types::Dav1dLoopFilterDSPContext as Dsp8;
use crate::types::Av1FilterLUT as Lut8;
use crate::common::cpu::{dav1d_init_cpu, dav1d_set_cpu_flags_mask};
use crate::common::lf_mask::dav1d_calc_eih;
use crate::types::Av1FilterLUT as CommonLut;

const B4_STRIDE: usize = 32;
const LVL_ROWS: usize = 34;
const BUF_W: usize = 192;
const BUF_H: usize = 160;
const MARGIN_Y: usize = 16;
const MARGIN_X: usize = 32;

struct Rng(u32);

impl Rng {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }
}

#[repr(C, align(32))]
#[derive(Clone)]
struct AlignedBuf8([u8; BUF_W * BUF_H]);

#[repr(C, align(32))]
#[derive(Clone)]
struct AlignedBuf16([u16; BUF_W * BUF_H]);

fn init_dsp8(mask: u32) -> Dsp8 {
    let _guard = crate::simd::cpu::CPU_MASK_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    unsafe {
        dav1d_init_cpu();
        dav1d_set_cpu_flags_mask(mask);
        let mut dsp: Dsp8 = core::mem::zeroed();
        dav1d_loop_filter_dsp_init_8bpc(&mut dsp);
        dav1d_set_cpu_flags_mask(!0);
        dsp
    }
}

fn init_dsp16(mask: u32) -> Dsp16 {
    let _guard = crate::simd::cpu::CPU_MASK_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    unsafe {
        dav1d_init_cpu();
        dav1d_set_cpu_flags_mask(mask);
        let mut dsp: Dsp16 = core::mem::zeroed();
        dav1d_loop_filter_dsp_init_16bpc(&mut dsp);
        dav1d_set_cpu_flags_mask(!0);
        dsp
    }
}

fn make_lut(sharpness: c_int) -> CommonLut {
    let mut lut: CommonLut = unsafe { core::mem::zeroed() };
    unsafe { dav1d_calc_eih(&mut lut, sharpness) };
    lut
}

/// Fill a pixel plane with a mix of smooth (flat6/flat8/flat16-triggering) and
/// sharp-edge (wd4/hev-triggering) regions.
fn fill_pixels_8(buf: &mut AlignedBuf8, rng: &mut Rng, smooth: bool) {
    if smooth {
        let base = (rng.next() % 240 + 8) as u8;
        for px in buf.0.iter_mut() {
            let delta = (rng.next() % 3) as i32 - 1;
            *px = (base as i32 + delta).clamp(0, 255) as u8;
        }
    } else {
        for px in buf.0.iter_mut() {
            *px = (rng.next() & 0xff) as u8;
        }
    }
}

fn fill_pixels_16(buf: &mut AlignedBuf16, rng: &mut Rng, bitdepth_max: u16, smooth: bool) {
    if smooth {
        let base = ((rng.next() % (bitdepth_max as u32 - 32)) + 16) as i32;
        let step = if bitdepth_max > 1023 { 4 } else { 1 };
        for px in buf.0.iter_mut() {
            let delta = ((rng.next() % 3) as i32 - 1) * step;
            *px = (base + delta).clamp(0, bitdepth_max as i32) as u16;
        }
    } else {
        for px in buf.0.iter_mut() {
            *px = (rng.next() as u16) & bitdepth_max;
        }
    }
}

fn fill_levels(grid: &mut [[u8; 4]], rng: &mut Rng, active_ch: usize, poison: [u8; 3]) {
    for entry in grid.iter_mut() {
        // Include frequent zeros so neighbor fallback (l[-1] / l[-b4_stride])
        // and L == 0 skip paths are thoroughly exercised.
        let r = rng.next() % 10;
        let lvl = if r < 3 {
            0
        } else {
            (rng.next() % 63 + 1) as u8
        };
        let mut idx = 0;
        for ch in 0..4 {
            if ch == active_ch {
                entry[ch] = lvl;
            } else {
                entry[ch] = poison[idx];
                idx += 1;
            }
        }
    }
}

/// Disjoint mask sets covering wd4, wd6/wd8, wd16, skipped groups, mixed widths,
/// and upper-half bits.
fn test_masks(is_uv: bool, w: c_int) -> Vec<[u32; 4]> {
    let full = if w >= 32 { !0u32 } else { (1u32 << w) - 1 };
    if is_uv {
        vec![
            [0, 0, 0, 0],
            [0x0001_0001 & full, 0, 0, 0],
            [0, 0x0003_0003 & full, 0, 0],
            [0x5555_5555 & full, 0xaaaa_aaaa & full, 0, 0],
            [0x00f0_000f & full, 0x0f00_f000 & full, 0, 0],
            [0x8000_0000 & full, 0x0001_0000 & full, 0, 0],
            [full, 0, 0, 0],
            [0, full, 0, 0],
        ]
    } else {
        vec![
            [0, 0, 0, 0],
            [0x0000_0001 & full, 0, 0, 0],
            [0, 0x0000_0002 & full, 0, 0],
            [0, 0, 0x0000_0004 & full, 0],
            [0x1111_1111 & full, 0x2222_2222 & full, 0x4444_4444 & full, 0],
            [0x00ff_0000 & full, 0x0000_00ff & full, 0xff00_0000 & full, 0],
            [0x8000_0001 & full, 0x0001_0000 & full, 0x0000_0100 & full, 0],
            [full, 0, 0, 0],
            [0, full, 0, 0],
            [0, 0, full, 0],
        ]
    }
}

#[test]
fn simd_loopfilter_matches_c_with_non_zero_neighbor_level_bytes() {
    let dsp8_simd = init_dsp8(!0);
    let dsp8_c = init_dsp8(0);
    let dsp16_simd = init_dsp16(!0);
    let dsp16_c = init_dsp16(0);

    // Confirm SIMD slots are actually under test when supported on this CPU.
    #[cfg(target_arch = "aarch64")]
    let expect_simd = true;
    #[cfg(target_arch = "x86_64")]
    let expect_simd = std::arch::is_x86_feature_detected!("avx2");
    if expect_simd {
        assert_ne!(
            dsp8_simd.loop_filter_sb[0][0].map(|f| f as usize),
            dsp8_c.loop_filter_sb[0][0].map(|f| f as usize)
        );
        assert_ne!(
            dsp16_simd.loop_filter_sb[0][0].map(|f| f as usize),
            dsp16_c.loop_filter_sb[0][0].map(|f| f as usize)
        );
    }

    let mut rng = Rng(0x5730_1234);
    let mut grid = vec![[0u8; 4]; LVL_ROWS * B4_STRIDE];
    let mut buf8_simd = Box::new(AlignedBuf8([0; BUF_W * BUF_H]));
    let mut buf8_c = Box::new(AlignedBuf8([0; BUF_W * BUF_H]));
    let mut buf16_simd = Box::new(AlignedBuf16([0; BUF_W * BUF_H]));
    let mut buf16_c = Box::new(AlignedBuf16([0; BUF_W * BUF_H]));

    // (plane_idx, dir_idx, channel_offsets, widths)
    // dir_idx: 0 = H (cols), 1 = V (rows)
    let configs: [(usize, usize, &[usize], &[c_int]); 4] = [
        (0, 0, &[0], &[16, 32]),    // lpf_h_sb_y -> channel 0
        (0, 1, &[1], &[16, 32]),    // lpf_v_sb_y -> channel 1
        (1, 0, &[2, 3], &[8, 16]),  // lpf_h_sb_uv -> channel 2 (U) and 3 (V)
        (1, 1, &[2, 3], &[8, 16]),  // lpf_v_sb_uv -> channel 2 (U) and 3 (V)
    ];

    for &(plane, dir, channels, widths) in &configs {
        let is_uv = plane == 1;
        let f8_simd = dsp8_simd.loop_filter_sb[plane][dir].unwrap();
        let f8_c = dsp8_c.loop_filter_sb[plane][dir].unwrap();
        let f16_simd = dsp16_simd.loop_filter_sb[plane][dir].unwrap();
        let f16_c = dsp16_c.loop_filter_sb[plane][dir].unwrap();

        for &ch in channels {
            for &w in widths {
                for mask in test_masks(is_uv, w) {
                    for sharpness in [0, 2, 5, 7] {
                        let lut = make_lut(sharpness);
                        for smooth in [false, true] {
                            for poison in [[0, 0, 0], [0x3f, 0xaa, 0xff]] {
                                fill_levels(&mut grid, &mut rng, ch, poison);
                                let lvl_idx = if dir == 0 {
                                    // H: needs column to the left (col 0)
                                    B4_STRIDE + 1
                                } else {
                                    // V: needs row above (row 0)
                                    B4_STRIDE
                                };
                                let lvl_ptr = unsafe {
                                    grid.as_ptr().add(lvl_idx).cast::<u8>().add(ch).cast::<[u8; 4]>()
                                };

                                // 8 bpc
                                fill_pixels_8(&mut buf8_simd, &mut rng, smooth);
                                buf8_c.0.copy_from_slice(&buf8_simd.0);
                                let dst_off = MARGIN_Y * BUF_W + MARGIN_X;
                                unsafe {
                                    f8_simd(
                                        buf8_simd.0.as_mut_ptr().add(dst_off),
                                        BUF_W as isize,
                                        mask.as_ptr(),
                                        lvl_ptr,
                                        B4_STRIDE as isize,
                                        (&raw const lut).cast::<Lut8>(),
                                        w,
                                    );
                                    f8_c(
                                        buf8_c.0.as_mut_ptr().add(dst_off),
                                        BUF_W as isize,
                                        mask.as_ptr(),
                                        lvl_ptr,
                                        B4_STRIDE as isize,
                                        (&raw const lut).cast::<Lut8>(),
                                        w,
                                    );
                                }
                                assert_eq!(
                                    buf8_simd.0, buf8_c.0,
                                    "8bpc mismatch plane={plane} dir={dir} ch={ch} w={w} sharp={sharpness} smooth={smooth} mask={mask:#x?} poison={poison:#x?}"
                                );

                                // 10 bpc and 12 bpc
                                for bitdepth_max in [1023u16, 4095u16] {
                                    fill_pixels_16(&mut buf16_simd, &mut rng, bitdepth_max, smooth);
                                    buf16_c.0.copy_from_slice(&buf16_simd.0);
                                    let stride_bytes = (BUF_W * core::mem::size_of::<u16>()) as isize;
                                    unsafe {
                                        f16_simd(
                                            buf16_simd.0.as_mut_ptr().add(dst_off),
                                            stride_bytes,
                                            mask.as_ptr(),
                                            lvl_ptr,
                                            B4_STRIDE as isize,
                                            (&raw const lut).cast::<Lut16>(),
                                            w,
                                            bitdepth_max as c_int,
                                        );
                                        f16_c(
                                            buf16_c.0.as_mut_ptr().add(dst_off),
                                            stride_bytes,
                                            mask.as_ptr(),
                                            lvl_ptr,
                                            B4_STRIDE as isize,
                                            (&raw const lut).cast::<Lut16>(),
                                            w,
                                            bitdepth_max as c_int,
                                        );
                                    }
                                    assert_eq!(
                                        buf16_simd.0, buf16_c.0,
                                        "16bpc({bitdepth_max}) mismatch plane={plane} dir={dir} ch={ch} w={w} sharp={sharpness} smooth={smooth} mask={mask:#x?} poison={poison:#x?}"
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Shared level buffer whose individual bytes within each `[u8; 4]` entry are
/// accessed concurrently by disjoint channels (mirroring `f->lf.level` in 4:2:0
/// multi-threaded decoding).
struct SharedLevels {
    cells: Box<[UnsafeCell<[u8; 4]>]>,
}

// SAFETY: Tests ensure the writer thread only writes channel bytes strictly
// disjoint from the channel byte read by the loopfilter under test.
unsafe impl Sync for SharedLevels {}

/// Reproduces issue #573 directly: while a writer thread concurrently mutates
/// neighbor channel bytes of every `[u8; 4]` entry (e.g. `[2]` and `[3]` for
/// chroma while luma loopfilters read `[0]` or `[1]`), each SIMD loopfilter
/// kernel must stay race-free under TSan and match the C scalar kernel.
#[test]
fn simd_loopfilter_concurrent_neighbor_channel_writes_are_race_free() {
    let dsp8_simd = init_dsp8(!0);
    let dsp8_c = init_dsp8(0);
    let dsp16_simd = init_dsp16(!0);
    let dsp16_c = init_dsp16(0);

    let mut rng = Rng(0x5730_cafe);
    let lut = make_lut(3);
    let mut buf8_base = Box::new(AlignedBuf8([0; BUF_W * BUF_H]));
    let mut buf8_simd = Box::new(AlignedBuf8([0; BUF_W * BUF_H]));
    let mut buf8_c = Box::new(AlignedBuf8([0; BUF_W * BUF_H]));
    let mut buf16_base = Box::new(AlignedBuf16([0; BUF_W * BUF_H]));
    let mut buf16_simd = Box::new(AlignedBuf16([0; BUF_W * BUF_H]));
    let mut buf16_c = Box::new(AlignedBuf16([0; BUF_W * BUF_H]));
    fill_pixels_8(&mut buf8_base, &mut rng, true);
    fill_pixels_16(&mut buf16_base, &mut rng, 1023, true);

    // (plane, dir, read_ch, write_channels, w, mask)
    let cases: [(usize, usize, usize, [usize; 3], c_int, [u32; 4]); 4] = [
        (0, 0, 0, [1, 2, 3], 32, [0x1111_1111, 0x2222_2222, 0x4444_4444, 0]),
        (0, 1, 1, [0, 2, 3], 32, [0x1111_1111, 0x2222_2222, 0x4444_4444, 0]),
        (1, 0, 2, [0, 1, 3], 16, [0x5555, 0xaaaa, 0, 0]),
        (1, 1, 3, [0, 1, 2], 16, [0x5555, 0xaaaa, 0, 0]),
    ];

    let dst_off = MARGIN_Y * BUF_W + MARGIN_X;
    let stride16 = (BUF_W * core::mem::size_of::<u16>()) as isize;

    for &(plane, dir, read_ch, write_chs, w, mask) in &cases {
        let mut init = Vec::with_capacity(LVL_ROWS * B4_STRIDE);
        let mut c_levels = vec![[0u8; 4]; LVL_ROWS * B4_STRIDE];
        for i in 0..(LVL_ROWS * B4_STRIDE) {
            let v = if rng.next() % 4 == 0 {
                0
            } else {
                (rng.next() % 63 + 1) as u8
            };
            let mut entry = [0u8; 4];
            entry[read_ch] = v;
            c_levels[i] = entry;
            init.push(UnsafeCell::new(entry));
        }
        let shared = Arc::new(SharedLevels {
            cells: init.into_boxed_slice(),
        });
        let stop = Arc::new(AtomicBool::new(false));
        let ready = Arc::new(AtomicBool::new(false));

        let shared_w = Arc::clone(&shared);
        let stop_w = Arc::clone(&stop);
        let ready_w = Arc::clone(&ready);
        let writer = std::thread::spawn(move || {
            let mut val: u8 = 1;
            ready_w.store(true, Ordering::Release);
            while !stop_w.load(Ordering::Acquire) {
                for cell in shared_w.cells.iter() {
                    let base = cell.get().cast::<u8>();
                    for &wch in &write_chs {
                        // SAFETY: `wch != read_ch`, so this byte is never read
                        // by the loopfilter thread.
                        unsafe { ptr::write(base.add(wch), val) };
                    }
                    val = val.wrapping_add(1);
                }
            }
        });

        while !ready.load(Ordering::Acquire) {
            std::thread::yield_now();
        }

        let lvl_idx = if dir == 0 { B4_STRIDE + 1 } else { B4_STRIDE };
        let lvl_simd = unsafe {
            shared.cells[lvl_idx]
                .get()
                .cast::<u8>()
                .add(read_ch)
                .cast::<[u8; 4]>()
        };
        let lvl_c = unsafe {
            c_levels
                .as_ptr()
                .add(lvl_idx)
                .cast::<u8>()
                .add(read_ch)
                .cast::<[u8; 4]>()
        };

        let f8_simd = dsp8_simd.loop_filter_sb[plane][dir].unwrap();
        let f8_c = dsp8_c.loop_filter_sb[plane][dir].unwrap();
        let f16_simd = dsp16_simd.loop_filter_sb[plane][dir].unwrap();
        let f16_c = dsp16_c.loop_filter_sb[plane][dir].unwrap();

        buf8_c.0.copy_from_slice(&buf8_base.0);
        buf16_c.0.copy_from_slice(&buf16_base.0);
        unsafe {
            f8_c(
                buf8_c.0.as_mut_ptr().add(dst_off),
                BUF_W as isize,
                mask.as_ptr(),
                lvl_c,
                B4_STRIDE as isize,
                (&raw const lut).cast::<Lut8>(),
                w,
            );
            f16_c(
                buf16_c.0.as_mut_ptr().add(dst_off),
                stride16,
                mask.as_ptr(),
                lvl_c,
                B4_STRIDE as isize,
                (&raw const lut).cast::<Lut16>(),
                w,
                1023,
            );
        }

        for _ in 0..64 {
            buf8_simd.0.copy_from_slice(&buf8_base.0);
            buf16_simd.0.copy_from_slice(&buf16_base.0);
            unsafe {
                f8_simd(
                    buf8_simd.0.as_mut_ptr().add(dst_off),
                    BUF_W as isize,
                    mask.as_ptr(),
                    lvl_simd,
                    B4_STRIDE as isize,
                    (&raw const lut).cast::<Lut8>(),
                    w,
                );
                f16_simd(
                    buf16_simd.0.as_mut_ptr().add(dst_off),
                    stride16,
                    mask.as_ptr(),
                    lvl_simd,
                    B4_STRIDE as isize,
                    (&raw const lut).cast::<Lut16>(),
                    w,
                    1023,
                );
            }
            assert_eq!(buf8_simd.0, buf8_c.0);
            assert_eq!(buf16_simd.0, buf16_c.0);
        }

        stop.store(true, Ordering::Release);
        writer.join().unwrap();
    }
}
