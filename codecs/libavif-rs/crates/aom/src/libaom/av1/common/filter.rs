/*
 * Copyright (c) 2022, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/common/filter.h: the functions and tables that more than one module uses.

use crate::types::*;

const AV1_BILINEAR_FILTERS: crate::platform::Aligned256<[InterpKernel; 16]> =
    crate::platform::Aligned256([
        [0, 0, 0, 128, 0, 0, 0, 0],
        [0, 0, 0, 120, 8, 0, 0, 0],
        [0, 0, 0, 112, 16, 0, 0, 0],
        [0, 0, 0, 104, 24, 0, 0, 0],
        [0, 0, 0, 96, 32, 0, 0, 0],
        [0, 0, 0, 88, 40, 0, 0, 0],
        [0, 0, 0, 80, 48, 0, 0, 0],
        [0, 0, 0, 72, 56, 0, 0, 0],
        [0, 0, 0, 64, 64, 0, 0, 0],
        [0, 0, 0, 56, 72, 0, 0, 0],
        [0, 0, 0, 48, 80, 0, 0, 0],
        [0, 0, 0, 40, 88, 0, 0, 0],
        [0, 0, 0, 32, 96, 0, 0, 0],
        [0, 0, 0, 24, 104, 0, 0, 0],
        [0, 0, 0, 16, 112, 0, 0, 0],
        [0, 0, 0, 8, 120, 0, 0, 0],
    ]);

const AV1_INTRABC_BILINEAR_FILTER: crate::platform::Aligned256<[i16; 32]> =
    crate::platform::Aligned256([
        128, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 64, 64, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0,
    ]);

const AV1_SUB_PEL_FILTERS_12SHARP: crate::platform::Aligned256<[[i16; 12]; 16]> =
    crate::platform::Aligned256([
        [0, 0, 0, 0, 0, 128, 0, 0, 0, 0, 0, 0],
        [0, 1, -2, 3, -7, 127, 8, -4, 2, -1, 1, 0],
        [-1, 2, -3, 6, -13, 124, 18, -8, 4, -2, 2, -1],
        [-1, 3, -4, 8, -18, 120, 28, -12, 7, -4, 2, -1],
        [-1, 3, -6, 10, -21, 115, 38, -15, 8, -5, 3, -1],
        [-2, 4, -6, 12, -24, 108, 49, -18, 10, -6, 3, -2],
        [-2, 4, -7, 13, -25, 100, 60, -21, 11, -7, 4, -2],
        [-2, 4, -7, 13, -26, 91, 71, -24, 13, -7, 4, -2],
        [-2, 4, -7, 13, -25, 81, 81, -25, 13, -7, 4, -2],
        [-2, 4, -7, 13, -24, 71, 91, -26, 13, -7, 4, -2],
        [-2, 4, -7, 11, -21, 60, 100, -25, 13, -7, 4, -2],
        [-2, 3, -6, 10, -18, 49, 108, -24, 12, -6, 4, -2],
        [-1, 3, -5, 8, -15, 38, 115, -21, 10, -6, 3, -1],
        [-1, 2, -4, 7, -12, 28, 120, -18, 8, -4, 3, -1],
        [-1, 2, -2, 4, -8, 18, 124, -13, 6, -3, 2, -1],
        [0, 1, -1, 2, -4, 8, 127, -7, 3, -2, 1, 0],
    ]);

const AV1_SUB_PEL_FILTERS_4: crate::platform::Aligned256<[InterpKernel; 16]> =
    crate::platform::Aligned256([
        [0, 0, 0, 128, 0, 0, 0, 0],
        [0, 0, -4, 126, 8, -2, 0, 0],
        [0, 0, -8, 122, 18, -4, 0, 0],
        [0, 0, -10, 116, 28, -6, 0, 0],
        [0, 0, -12, 110, 38, -8, 0, 0],
        [0, 0, -12, 102, 48, -10, 0, 0],
        [0, 0, -14, 94, 58, -10, 0, 0],
        [0, 0, -12, 84, 66, -10, 0, 0],
        [0, 0, -12, 76, 76, -12, 0, 0],
        [0, 0, -10, 66, 84, -12, 0, 0],
        [0, 0, -10, 58, 94, -14, 0, 0],
        [0, 0, -10, 48, 102, -12, 0, 0],
        [0, 0, -8, 38, 110, -12, 0, 0],
        [0, 0, -6, 28, 116, -10, 0, 0],
        [0, 0, -4, 18, 122, -8, 0, 0],
        [0, 0, -2, 8, 126, -4, 0, 0],
    ]);

const AV1_SUB_PEL_FILTERS_4SMOOTH: crate::platform::Aligned256<[InterpKernel; 16]> =
    crate::platform::Aligned256([
        [0, 0, 0, 128, 0, 0, 0, 0],
        [0, 0, 30, 62, 34, 2, 0, 0],
        [0, 0, 26, 62, 36, 4, 0, 0],
        [0, 0, 22, 62, 40, 4, 0, 0],
        [0, 0, 20, 60, 42, 6, 0, 0],
        [0, 0, 18, 58, 44, 8, 0, 0],
        [0, 0, 16, 56, 46, 10, 0, 0],
        [0, 0, 14, 54, 48, 12, 0, 0],
        [0, 0, 12, 52, 52, 12, 0, 0],
        [0, 0, 12, 48, 54, 14, 0, 0],
        [0, 0, 10, 46, 56, 16, 0, 0],
        [0, 0, 8, 44, 58, 18, 0, 0],
        [0, 0, 6, 42, 60, 20, 0, 0],
        [0, 0, 4, 40, 62, 22, 0, 0],
        [0, 0, 4, 36, 62, 26, 0, 0],
        [0, 0, 2, 34, 62, 30, 0, 0],
    ]);

const AV1_SUB_PEL_FILTERS_8: crate::platform::Aligned256<[InterpKernel; 16]> =
    crate::platform::Aligned256([
        [0, 0, 0, 128, 0, 0, 0, 0],
        [0, 2, -6, 126, 8, -2, 0, 0],
        [0, 2, -10, 122, 18, -4, 0, 0],
        [0, 2, -12, 116, 28, -8, 2, 0],
        [0, 2, -14, 110, 38, -10, 2, 0],
        [0, 2, -14, 102, 48, -12, 2, 0],
        [0, 2, -16, 94, 58, -12, 2, 0],
        [0, 2, -14, 84, 66, -12, 2, 0],
        [0, 2, -14, 76, 76, -14, 2, 0],
        [0, 2, -12, 66, 84, -14, 2, 0],
        [0, 2, -12, 58, 94, -16, 2, 0],
        [0, 2, -12, 48, 102, -14, 2, 0],
        [0, 2, -10, 38, 110, -14, 2, 0],
        [0, 2, -8, 28, 116, -12, 2, 0],
        [0, 0, -4, 18, 122, -10, 2, 0],
        [0, 0, -2, 8, 126, -6, 2, 0],
    ]);

const AV1_SUB_PEL_FILTERS_8SHARP: crate::platform::Aligned256<[InterpKernel; 16]> =
    crate::platform::Aligned256([
        [0, 0, 0, 128, 0, 0, 0, 0],
        [-2, 2, -6, 126, 8, -2, 2, 0],
        [-2, 6, -12, 124, 16, -6, 4, -2],
        [-2, 8, -18, 120, 26, -10, 6, -2],
        [-4, 10, -22, 116, 38, -14, 6, -2],
        [-4, 10, -22, 108, 48, -18, 8, -2],
        [-4, 10, -24, 100, 60, -20, 8, -2],
        [-4, 10, -24, 90, 70, -22, 10, -2],
        [-4, 12, -24, 80, 80, -24, 12, -4],
        [-2, 10, -22, 70, 90, -24, 10, -4],
        [-2, 8, -20, 60, 100, -24, 10, -4],
        [-2, 8, -18, 48, 108, -22, 10, -4],
        [-2, 6, -14, 38, 116, -22, 10, -4],
        [-2, 6, -10, 26, 120, -18, 8, -2],
        [-2, 4, -6, 16, 124, -12, 6, -2],
        [0, 2, -2, 8, 126, -6, 2, -2],
    ]);

const AV1_SUB_PEL_FILTERS_8SMOOTH: crate::platform::Aligned256<[InterpKernel; 16]> =
    crate::platform::Aligned256([
        [0, 0, 0, 128, 0, 0, 0, 0],
        [0, 2, 28, 62, 34, 2, 0, 0],
        [0, 0, 26, 62, 36, 4, 0, 0],
        [0, 0, 22, 62, 40, 4, 0, 0],
        [0, 0, 20, 60, 42, 6, 0, 0],
        [0, 0, 18, 58, 44, 8, 0, 0],
        [0, 0, 16, 56, 46, 10, 0, 0],
        [0, -2, 16, 54, 48, 12, 0, 0],
        [0, -2, 14, 52, 52, 14, -2, 0],
        [0, 0, 12, 48, 54, 16, -2, 0],
        [0, 0, 10, 46, 56, 16, 0, 0],
        [0, 0, 8, 44, 58, 18, 0, 0],
        [0, 0, 6, 42, 60, 20, 0, 0],
        [0, 0, 4, 40, 62, 22, 0, 0],
        [0, 0, 4, 36, 62, 26, 0, 0],
        [0, 0, 2, 34, 62, 28, 2, 0],
    ]);

const fn kernel_table_ptr<const N: usize, const M: usize>(
    table: &'static crate::platform::Aligned256<[[i16; M]; N]>,
) -> *const i16 {
    table.0.as_ptr().cast::<i16>()
}

const fn flat_table_ptr<const N: usize>(
    table: &'static crate::platform::Aligned256<[i16; N]>,
) -> *const i16 {
    table.0.as_ptr()
}

const AV1_INTERP_4TAP: [InterpFilterParams; 4] = [
    InterpFilterParams {
        filter_ptr: kernel_table_ptr(&AV1_SUB_PEL_FILTERS_4),
        taps: SUBPEL_TAPS as u16,
        interp_filter: EIGHTTAP_REGULAR,
    },
    InterpFilterParams {
        filter_ptr: kernel_table_ptr(&AV1_SUB_PEL_FILTERS_4SMOOTH),
        taps: SUBPEL_TAPS as u16,
        interp_filter: EIGHTTAP_SMOOTH,
    },
    InterpFilterParams {
        filter_ptr: kernel_table_ptr(&AV1_SUB_PEL_FILTERS_4),
        taps: SUBPEL_TAPS as u16,
        interp_filter: EIGHTTAP_REGULAR,
    },
    InterpFilterParams {
        filter_ptr: kernel_table_ptr(&AV1_BILINEAR_FILTERS),
        taps: SUBPEL_TAPS as u16,
        interp_filter: BILINEAR,
    },
];

const AV1_INTERP_FILTER_PARAMS_LIST: [InterpFilterParams; 5] = [
    InterpFilterParams {
        filter_ptr: kernel_table_ptr(&AV1_SUB_PEL_FILTERS_8),
        taps: SUBPEL_TAPS as u16,
        interp_filter: EIGHTTAP_REGULAR,
    },
    InterpFilterParams {
        filter_ptr: kernel_table_ptr(&AV1_SUB_PEL_FILTERS_8SMOOTH),
        taps: SUBPEL_TAPS as u16,
        interp_filter: EIGHTTAP_SMOOTH,
    },
    InterpFilterParams {
        filter_ptr: kernel_table_ptr(&AV1_SUB_PEL_FILTERS_8SHARP),
        taps: SUBPEL_TAPS as u16,
        interp_filter: MULTITAP_SHARP,
    },
    InterpFilterParams {
        filter_ptr: kernel_table_ptr(&AV1_BILINEAR_FILTERS),
        taps: SUBPEL_TAPS as u16,
        interp_filter: BILINEAR,
    },
    InterpFilterParams {
        filter_ptr: kernel_table_ptr(&AV1_SUB_PEL_FILTERS_12SHARP),
        taps: 12,
        interp_filter: MULTITAP_SHARP2,
    },
];

const AV1_INTRABC_FILTER_PARAMS: InterpFilterParams = InterpFilterParams {
    filter_ptr: flat_table_ptr(&AV1_INTRABC_BILINEAR_FILTER),
    taps: 2,
    interp_filter: BILINEAR,
};

pub(crate) static mut av1_interp_4tap: [InterpFilterParams; 4] = AV1_INTERP_4TAP;
pub(crate) static mut av1_interp_filter_params_list: [InterpFilterParams; 5] =
    AV1_INTERP_FILTER_PARAMS_LIST;
pub(crate) static mut av1_intrabc_filter_params: InterpFilterParams = AV1_INTRABC_FILTER_PARAMS;

/// Returns the subpel filter tap slice for `(interp_filter, w, subpel)` in safe Rust.
#[cfg(test)]
#[inline]
pub(crate) fn interp_filter_subpel_kernel(
    interp_filter: InterpFilter,
    w: i32,
    subpel: usize,
) -> &'static [i16] {
    if w <= 4 && interp_filter != MULTITAP_SHARP2 {
        match interp_filter {
            EIGHTTAP_REGULAR | MULTITAP_SHARP => &AV1_SUB_PEL_FILTERS_4.0[subpel],
            EIGHTTAP_SMOOTH => &AV1_SUB_PEL_FILTERS_4SMOOTH.0[subpel],
            BILINEAR => &AV1_BILINEAR_FILTERS.0[subpel],
            _ => panic!("invalid 4-tap interp_filter: {interp_filter}"),
        }
    } else {
        match interp_filter {
            EIGHTTAP_REGULAR => &AV1_SUB_PEL_FILTERS_8.0[subpel],
            EIGHTTAP_SMOOTH => &AV1_SUB_PEL_FILTERS_8SMOOTH.0[subpel],
            MULTITAP_SHARP => &AV1_SUB_PEL_FILTERS_8SHARP.0[subpel],
            BILINEAR => &AV1_BILINEAR_FILTERS.0[subpel],
            MULTITAP_SHARP2 => &AV1_SUB_PEL_FILTERS_12SHARP.0[subpel],
            _ => panic!("invalid interp_filter: {interp_filter}"),
        }
    }
}

#[inline]
pub(crate) extern "C-unwind" fn av1_broadcast_interp_filter(
    filter: InterpFilter,
) -> int_interpfilters {
    int_interpfilters {
        as_filters: InterpFilters {
            y_filter: filter as u16,
            x_filter: filter as u16,
        },
    }
}

#[inline]
pub(crate) extern "C-unwind" fn av1_extract_interp_filter(
    filters: int_interpfilters,
    dir: i32,
) -> InterpFilter {
    // SAFETY: `int_interpfilters` is a `#[repr(C)]` union of `u32` and
    // `InterpFilters { y_filter: u16, x_filter: u16 }`; every bit pattern is
    // valid for `as_filters`.
    let f = unsafe { filters.as_filters };
    (if dir != 0 { f.x_filter } else { f.y_filter }) as InterpFilter
}

#[inline]
pub(crate) extern "C-unwind" fn av1_get_interp_filter_params_with_block_size(
    interp_filter: InterpFilter,
    w: i32,
) -> *const InterpFilterParams {
    if w <= 4 && interp_filter != MULTITAP_SHARP2 {
        let table: &'static [InterpFilterParams; 4] = &AV1_INTERP_4TAP;
        &table[interp_filter as usize]
    } else {
        let table: &'static [InterpFilterParams; 5] = &AV1_INTERP_FILTER_PARAMS_LIST;
        &table[interp_filter as usize]
    }
}

// SAFETY: caller guarantees `filter_params` points to a valid
// `InterpFilterParams` whose `filter_ptr` covers at least
// `(subpel + 1) * filter_params.taps` readable `i16` values (with `subpel >= 0`).
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_interp_filter_subpel_kernel(
    filter_params: *const InterpFilterParams,
    subpel: i32,
) -> *const i16 {
    let params = &*filter_params;
    params
        .filter_ptr
        .offset((params.taps as isize) * (subpel as isize))
}

#[inline]
pub(crate) extern "C-unwind" fn av1_unswitchable_filter(filter: InterpFilter) -> InterpFilter {
    if filter == SWITCHABLE {
        EIGHTTAP_REGULAR
    } else {
        filter
    }
}

#[inline]
pub(crate) fn clear_interp_filter_allowed_mask(
    allow_interp_mask: u16,
    filt_type: DUAL_FILTER_TYPE,
) -> u16 {
    let tmp = !(1u16 << (filt_type as u32));
    allow_interp_mask & (tmp & (ALLOW_ALL_INTERP_FILT_MASK as u16))
}

// SAFETY: caller guarantees `allow_interp_mask` points to an initialized
// writable `u16`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn reset_interp_filter_allowed_mask(
    allow_interp_mask: *mut u16,
    filt_type: DUAL_FILTER_TYPE,
) {
    *allow_interp_mask = clear_interp_filter_allowed_mask(*allow_interp_mask, filt_type);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broadcast_extract_and_unswitchable() {
        let f = av1_broadcast_interp_filter(EIGHTTAP_SMOOTH);
        assert_eq!(av1_extract_interp_filter(f, 0), EIGHTTAP_SMOOTH);
        assert_eq!(av1_extract_interp_filter(f, 1), EIGHTTAP_SMOOTH);

        let mixed = int_interpfilters {
            as_filters: InterpFilters {
                y_filter: EIGHTTAP_REGULAR as u16,
                x_filter: MULTITAP_SHARP as u16,
            },
        };
        assert_eq!(av1_extract_interp_filter(mixed, 0), EIGHTTAP_REGULAR);
        assert_eq!(av1_extract_interp_filter(mixed, 1), MULTITAP_SHARP);

        assert_eq!(av1_unswitchable_filter(SWITCHABLE), EIGHTTAP_REGULAR);
        assert_eq!(av1_unswitchable_filter(EIGHTTAP_SMOOTH), EIGHTTAP_SMOOTH);
        assert_eq!(av1_unswitchable_filter(BILINEAR), BILINEAR);
    }

    #[test]
    fn filter_tap_sums_and_selection() {
        for &filter in &[
            EIGHTTAP_REGULAR,
            EIGHTTAP_SMOOTH,
            MULTITAP_SHARP,
            BILINEAR,
            MULTITAP_SHARP2,
        ] {
            for &w in &[4, 8] {
                let params = av1_get_interp_filter_params_with_block_size(filter, w);
                let expected_taps = if filter == MULTITAP_SHARP2 { 12 } else { 8 };
                // SAFETY: `av1_get_interp_filter_params_with_block_size` returns a `'static` pointer.
                assert_eq!(unsafe { (*params).taps }, expected_taps);
                for subpel in 0..16 {
                    let taps = interp_filter_subpel_kernel(filter, w, subpel);
                    assert_eq!(taps.len(), expected_taps as usize);
                    assert_eq!(taps.iter().map(|&v| i32::from(v)).sum::<i32>(), 128);
                    // SAFETY: `subpel` is in `0..16`, within the static filter table.
                    let raw = unsafe {
                        core::slice::from_raw_parts(
                            av1_get_interp_filter_subpel_kernel(params, subpel as i32),
                            expected_taps as usize,
                        )
                    };
                    assert_eq!(raw, taps);
                }
            }
        }
        // 4-tap regular/sharp uses AV1_SUB_PEL_FILTERS_4 at w <= 4.
        assert_eq!(
            interp_filter_subpel_kernel(EIGHTTAP_REGULAR, 4, 8),
            &[0, 0, -12, 76, 76, -12, 0, 0]
        );
        // 8-tap sharp at w = 8 uses AV1_SUB_PEL_FILTERS_8SHARP.
        assert_eq!(
            interp_filter_subpel_kernel(MULTITAP_SHARP, 8, 8),
            &[-4, 12, -24, 80, 80, -24, 12, -4]
        );
    }

    #[test]
    fn allowed_mask_bit_clearing() {
        let all = ALLOW_ALL_INTERP_FILT_MASK as u16;
        let cleared = clear_interp_filter_allowed_mask(all, REG_REG as DUAL_FILTER_TYPE);
        assert_eq!(cleared, all & !(1u16 << (REG_REG as u32)));
        let cleared2 = clear_interp_filter_allowed_mask(0xffff, SHARP_SHARP as DUAL_FILTER_TYPE);
        assert_eq!(cleared2, all & !(1u16 << (SHARP_SHARP as u32)));
    }
}
