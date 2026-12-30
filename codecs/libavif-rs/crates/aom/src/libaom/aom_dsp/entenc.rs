/*
 * Copyright (c) 2001-2016, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/aom_dsp/entenc.c.

#![forbid(unsafe_code)]

use crate::aom_dsp::entcode::od_ec_tell_frac;
use crate::aom_ports::bitops::get_msb;
use crate::platform::c_assert;
use crate::types::*;

#[inline]
fn propagate_carry_bwd(buf: &mut [u8], mut offs: usize) {
    loop {
        let (sum, overflow) = buf[offs].overflowing_add(1);
        buf[offs] = sum;
        if !overflow {
            break;
        }
        offs = offs.wrapping_sub(1);
    }
}

#[inline]
fn write_enc_data_to_out_buf(
    out: &mut [u8],
    offs: usize,
    output: u64,
    carry: u64,
    num_bytes_ready: u8,
) -> u32 {
    let reg = (output << ((8 - num_bytes_ready as u32) << 3)).to_be_bytes();
    out[offs..offs + 8].copy_from_slice(&reg);
    if carry != 0 {
        c_assert!(
            offs > 0,
            c"offs > 0",
            c"upstream/aom/aom_dsp/entenc.h",
            95,
            c"write_enc_data_to_out_buf"
        );
        propagate_carry_bwd(out, offs - 1);
    }
    (offs as u32).wrapping_add(num_bytes_ready as u32)
}

#[inline]
fn od_ec_enc_normalize(enc: &mut od_ec_enc, mut low: od_ec_enc_window, rng: u32) {
    if enc.error != 0 {
        return;
    }
    let mut c = enc.cnt as i32;
    c_assert!(
        rng <= 65535,
        c"rng <= 65535U",
        c"upstream/aom/aom_dsp/entenc.c",
        63,
        c"od_ec_enc_normalize"
    );
    let d = 16 - (1 + get_msb(rng));
    let mut s = c + d;
    if s >= 40 {
        let offs = enc.offs as usize;
        let storage = enc.buf.len();
        if offs + 8 > storage {
            let new_storage = storage.saturating_mul(2).saturating_add(8);
            if new_storage > u32::MAX as usize
                || enc.buf.try_reserve(new_storage - storage).is_err()
            {
                enc.error = -1;
                return;
            }
            enc.buf.resize(new_storage, 0);
        }
        let num_bytes_ready = ((s >> 3) + 1) as u8;
        c += 24 - ((num_bytes_ready as i32) << 3);
        let mut output = low >> c;
        low &= ((1 as od_ec_enc_window) << c).wrapping_sub(1);
        let mut mask = 1u64 << ((num_bytes_ready as u32) << 3);
        let carry = output & mask;
        mask = mask.wrapping_sub(1);
        output &= mask;
        enc.offs = write_enc_data_to_out_buf(&mut enc.buf, offs, output, carry, num_bytes_ready);
        s = c + d - 24;
    }
    enc.low = low << d;
    enc.rng = (rng << d) as u16;
    enc.cnt = s as i16;
}

pub fn od_ec_enc_init(enc: &mut od_ec_enc, size: u32) {
    od_ec_enc_reset(enc);
    let size_usize = size as usize;
    enc.buf = Vec::new();
    if size_usize > 0 {
        if enc.buf.try_reserve_exact(size_usize).is_err() {
            enc.error = -1;
            return;
        }
        enc.buf.resize(size_usize, 0);
    }
}

pub fn od_ec_enc_reset(enc: &mut od_ec_enc) {
    enc.offs = 0;
    enc.low = 0;
    enc.rng = 0x8000;
    enc.cnt = -9;
    enc.error = 0;
}

pub fn od_ec_enc_clear(enc: &mut od_ec_enc) {
    enc.buf = Vec::new();
}

#[inline]
fn od_ec_encode_q15(enc: &mut od_ec_enc, fl: u32, fh: u32, s: i32, nsyms: i32) {
    let mut l = enc.low;
    let mut r = enc.rng as u32;
    c_assert!(
        32768 <= r,
        c"32768U <= r",
        c"upstream/aom/aom_dsp/entenc.c",
        168,
        c"od_ec_encode_q15"
    );
    c_assert!(
        fh <= fl,
        c"fh <= fl",
        c"upstream/aom/aom_dsp/entenc.c",
        169,
        c"od_ec_encode_q15"
    );
    c_assert!(
        fl <= 32768,
        c"fl <= 32768U",
        c"upstream/aom/aom_dsp/entenc.c",
        170,
        c"od_ec_encode_q15"
    );
    c_assert!(
        7 - EC_PROB_SHIFT >= 0,
        c"7 - EC_PROB_SHIFT >= 0",
        c"upstream/aom/aom_dsp/entenc.c",
        171,
        c"od_ec_encode_q15"
    );
    let n = nsyms - 1;
    if fl < CDF_PROB_TOP as u32 {
        let u = ((r >> 8).wrapping_mul(fl >> EC_PROB_SHIFT) >> (7 - EC_PROB_SHIFT))
            .wrapping_add((EC_MIN_PROB * (n - (s - 1))) as u32);
        let v = ((r >> 8).wrapping_mul(fh >> EC_PROB_SHIFT) >> (7 - EC_PROB_SHIFT))
            .wrapping_add((EC_MIN_PROB * (n - s)) as u32);
        l = l.wrapping_add(r.wrapping_sub(u) as od_ec_enc_window);
        r = u.wrapping_sub(v);
    } else {
        let v = ((r >> 8).wrapping_mul(fh >> EC_PROB_SHIFT) >> (7 - EC_PROB_SHIFT))
            .wrapping_add((EC_MIN_PROB * (n - s)) as u32);
        r = r.wrapping_sub(v);
    }
    od_ec_enc_normalize(enc, l, r);
}

#[inline]
pub fn od_ec_encode_bool_q15(enc: &mut od_ec_enc, val: i32, f: u32) {
    c_assert!(
        0 < f,
        c"0 < f",
        c"upstream/aom/aom_dsp/entenc.c",
        198,
        c"od_ec_encode_bool_q15"
    );
    c_assert!(
        f < 32768,
        c"f < 32768U",
        c"upstream/aom/aom_dsp/entenc.c",
        199,
        c"od_ec_encode_bool_q15"
    );
    let mut l = enc.low;
    let mut r = enc.rng as u32;
    c_assert!(
        32768 <= r,
        c"32768U <= r",
        c"upstream/aom/aom_dsp/entenc.c",
        202,
        c"od_ec_encode_bool_q15"
    );
    let mut v = (r >> 8).wrapping_mul(f >> EC_PROB_SHIFT) >> (7 - EC_PROB_SHIFT);
    v = v.wrapping_add(EC_MIN_PROB as u32);
    if val != 0 {
        l = l.wrapping_add(r.wrapping_sub(v) as od_ec_enc_window);
    }
    r = if val != 0 { v } else { r.wrapping_sub(v) };
    od_ec_enc_normalize(enc, l, r);
}

#[inline]
pub fn od_ec_encode_cdf_q15(enc: &mut od_ec_enc, s: i32, icdf: &[u16]) {
    let nsyms = icdf.len() as i32;
    c_assert!(
        s >= 0,
        c"s >= 0",
        c"upstream/aom/aom_dsp/entenc.c",
        225,
        c"od_ec_encode_cdf_q15"
    );
    c_assert!(
        s < nsyms,
        c"s < nsyms",
        c"upstream/aom/aom_dsp/entenc.c",
        226,
        c"od_ec_encode_cdf_q15"
    );
    c_assert!(
        icdf[(nsyms - 1) as usize] == 0,
        c"icdf[nsyms - 1] == OD_ICDF(CDF_PROB_TOP)",
        c"upstream/aom/aom_dsp/entenc.c",
        227,
        c"od_ec_encode_cdf_q15"
    );
    let fl = if s > 0 {
        icdf[(s - 1) as usize] as u32
    } else {
        CDF_PROB_TOP as u32
    };
    let fh = icdf[s as usize] as u32;
    od_ec_encode_q15(enc, fl, fh, s, nsyms);
}

pub fn od_ec_enc_done(enc: &mut od_ec_enc) -> Option<&[u8]> {
    if enc.error != 0 {
        return None;
    }
    let l = enc.low;
    let mut c = enc.cnt as i32;
    let mut s = 10 + c;
    let m: od_ec_enc_window = 0x3fff;
    let mut e = (l.wrapping_add(m) & !m) | m.wrapping_add(1);
    let mut offs = enc.offs as usize;
    let s_bits = (s + 7) >> 3;
    let b = s_bits.max(0) as usize;
    if offs + b > enc.buf.len() {
        let new_storage = offs + b;
        if new_storage > u32::MAX as usize
            || enc.buf.try_reserve(new_storage - enc.buf.len()).is_err()
        {
            enc.error = -1;
            return None;
        }
        enc.buf.resize(new_storage, 0);
    }
    if s > 0 {
        let mut n = (1u64 << (c + 16)).wrapping_sub(1);
        loop {
            c_assert!(
                offs < enc.buf.len(),
                c"offs < storage",
                c"upstream/aom/aom_dsp/entenc.c",
                293,
                c"od_ec_enc_done"
            );
            let val = (e >> (c + 16)) as u16;
            enc.buf[offs] = (val & 0xff) as u8;
            if val & 0x100 != 0 {
                c_assert!(
                    offs > 0,
                    c"offs > 0",
                    c"upstream/aom/aom_dsp/entenc.c",
                    297,
                    c"od_ec_enc_done"
                );
                propagate_carry_bwd(&mut enc.buf, offs - 1);
            }
            offs += 1;
            e &= n;
            s -= 8;
            c -= 8;
            n >>= 8;
            if s <= 0 {
                break;
            }
        }
    }
    Some(&enc.buf[..offs])
}

#[inline]
pub fn od_ec_enc_tell(enc: &od_ec_enc) -> i32 {
    ((enc.cnt as i32 + 10) as u32).wrapping_add(enc.offs.wrapping_mul(8)) as i32
}

#[inline]
pub fn od_ec_enc_tell_frac(enc: &od_ec_enc) -> u32 {
    od_ec_tell_frac(od_ec_enc_tell(enc) as u32, enc.rng as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::aom_dsp::entdec::{
        od_ec_dec_init, od_ec_dec_tell, od_ec_dec_tell_frac, od_ec_decode_cdf_q15,
    };
    use crate::aom_dsp::prob::update_cdf_slice;

    #[test]
    fn cdf_roundtrip_with_adaptation_and_carry_propagation() {
        let mut enc_cdf: [aom_cdf_prob; 5] = [24576, 16384, 8192, 0, 0];
        let mut dec_cdf = enc_cdf;
        let symbols: Vec<i32> = (0..512).map(|i| ((i * 7 + (i >> 3)) & 3) as i32).collect();

        let mut enc = od_ec_enc::default();
        od_ec_enc_init(&mut enc, 16); // force repeated buffer growth
        for &s in &symbols {
            od_ec_encode_cdf_q15(&mut enc, s, &enc_cdf[..4]);
            update_cdf_slice(&mut enc_cdf, s as i8, 4);
        }
        let enc_tell = od_ec_enc_tell(&enc);
        let enc_tell_frac = od_ec_enc_tell_frac(&enc);
        let bytes = od_ec_enc_done(&mut enc).expect("done").to_vec();
        assert!(enc_tell > 0 && enc_tell_frac > 0);
        od_ec_enc_clear(&mut enc);

        let mut dec = OdEcDecCore::default();
        od_ec_dec_init(&mut dec, &bytes);
        for (idx, &expected) in symbols.iter().enumerate() {
            let got = od_ec_decode_cdf_q15(&mut dec, &bytes, &dec_cdf[..4]);
            assert_eq!(got, expected, "CDF symbol mismatch at {idx}");
            update_cdf_slice(&mut dec_cdf, got as i8, 4);
        }
        assert_eq!(enc_cdf, dec_cdf);
        assert!(od_ec_dec_tell(&dec) <= (bytes.len() as i32) * 8 + 8);
        assert!(od_ec_dec_tell_frac(&dec) > 0);
    }
}
