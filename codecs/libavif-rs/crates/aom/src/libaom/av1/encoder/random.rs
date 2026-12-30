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

// Ported from upstream/aom/av1/encoder/random.h: the functions and tables that more than one module uses.

#[forbid(unsafe_code)]
pub(crate) mod safe {
    #[inline]
    pub(crate) fn lcg_next(state: &mut u32) -> u32 {
        *state = (*state as u64)
            .wrapping_mul(1103515245u64)
            .wrapping_add(12345u64) as u32;
        *state
    }

    #[inline]
    pub(crate) fn lcg_rand16(state: &mut u32) -> u32 {
        lcg_next(state).wrapping_div(65536).wrapping_rem(32768)
    }
}

// SAFETY: caller guarantees `state` points to a valid, aligned, initialized `u32`
// that is exclusively accessible for the duration of the call.
#[inline]
pub(crate) unsafe extern "C-unwind" fn lcg_next(state: *mut u32) -> u32 {
    safe::lcg_next(&mut *state)
}

// SAFETY: caller guarantees `state` points to a valid, aligned, initialized `u32`
// that is exclusively accessible for the duration of the call.
#[inline]
pub(crate) unsafe extern "C-unwind" fn lcg_rand16(state: *mut u32) -> u32 {
    safe::lcg_rand16(&mut *state)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lcg_sequence_matches_glibc_constants() {
        let mut s = 1u32;
        assert_eq!(safe::lcg_next(&mut s), 1103527590);
        assert_eq!(s, 1103527590);

        let mut s_raw = 1u32;
        let mut s_safe = 1u32;
        for _ in 0..32 {
            // SAFETY: `&raw mut s_raw` points to a valid local `u32`.
            let got = unsafe { lcg_rand16(&raw mut s_raw) };
            let expected = safe::lcg_rand16(&mut s_safe);
            assert_eq!(got, expected);
            assert!(got < 32768);
        }
    }
}
