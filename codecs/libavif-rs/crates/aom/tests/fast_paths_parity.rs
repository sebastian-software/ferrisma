//! Element-by-element bit-identity parity tests for `fast_paths` (#625).
//!
//! Compares `aom_quantize_b_helper_c`, `aom_highbd_quantize_b_helper_c`,
//! `av1_quantize_fp_facade`, and `av1_highbd_quantize_fp_facade` (with
//! quantization matrices active) against the exact scalar C `libaom 3.15.2`
//! specification across transform sizes, `log_scale` values, non-identity scan
//! permutations, boundary thresholds, out-of-range coefficients, and poisoned
//! output buffers.

use aom::aom_dsp::quantize::{aom_highbd_quantize_b_helper_c, aom_quantize_b_helper_c};

const AOM_QM_BITS: i32 = 5;
const AOM_QM_HALF: i32 = 1 << (AOM_QM_BITS - 1);

fn log_scaled(v: i16, log_scale: i32) -> i32 {
    (i32::from(v) + ((1 << log_scale) >> 1)) >> log_scale
}

fn make_scan_and_iscan(n: usize, seed: u64) -> (Vec<i16>, Vec<i16>) {
    let mut scan: Vec<i16> = (0..n as i16).collect();
    // Keep DC at scan[0] == 0 and deterministically permute AC positions.
    let mut s = seed ^ 0x9e37_79b9_7f4a_7c15;
    for i in (2..n).rev() {
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1);
        let j = 1 + ((s >> 33) as usize % i);
        scan.swap(i, j);
    }
    let mut iscan = vec![0i16; n];
    for (idx, &rc) in scan.iter().enumerate() {
        iscan[rc as usize] = idx as i16;
    }
    (scan, iscan)
}

fn ref_quantize_b(
    coeff: &[i32],
    zbin: [i16; 2],
    round: [i16; 2],
    quant: [i16; 2],
    quant_shift: [i16; 2],
    dequant: [i16; 2],
    scan: &[i16],
    qm: &[u8],
    iqm: &[u8],
    log_scale: i32,
    highbd: bool,
) -> (Vec<i32>, Vec<i32>, u16) {
    let n = coeff.len();
    let mut qcoeff = vec![0i32; n];
    let mut dqcoeff = vec![0i32; n];
    let zbins = [log_scaled(zbin[0], log_scale), log_scaled(zbin[1], log_scale)];
    let nzbins = [-zbins[0], -zbins[1]];
    let mut eob: i32 = -1;

    for (i, &rc_i16) in scan.iter().enumerate() {
        let rc = rc_i16 as usize;
        let idx = usize::from(rc != 0);
        let c = coeff[rc];
        let sign = if c < 0 { -1 } else { 0 };
        let abs_c = (c ^ sign).wrapping_sub(sign);
        let wt = i32::from(qm[rc]);
        let active = if highbd {
            let cwt = c.wrapping_mul(wt);
            cwt >= (zbins[idx] << AOM_QM_BITS) || cwt <= (nzbins[idx] << AOM_QM_BITS)
        } else {
            abs_c.wrapping_mul(wt) >= (zbins[idx] << AOM_QM_BITS)
        };
        if active {
            let r = log_scaled(round[idx], log_scale);
            let tmp = if highbd {
                i64::from(abs_c.wrapping_add(r)) * i64::from(wt)
            } else {
                i64::from(
                    abs_c
                        .wrapping_add(r)
                        .clamp(i32::from(i16::MIN), i32::from(i16::MAX)),
                ) * i64::from(wt)
            };
            let tmp2 = ((tmp * i64::from(quant[idx])) >> 16) + tmp;
            let abs_q =
                ((tmp2 * i64::from(quant_shift[idx])) >> (16 - log_scale + AOM_QM_BITS)) as i32;
            let deq = (i32::from(dequant[idx]) * i32::from(iqm[rc]) + AOM_QM_HALF) >> AOM_QM_BITS;
            let abs_dq = abs_q.wrapping_mul(deq) >> log_scale;
            qcoeff[rc] = (abs_q ^ sign).wrapping_sub(sign);
            dqcoeff[rc] = (abs_dq ^ sign).wrapping_sub(sign);
            if abs_q != 0 {
                eob = i as i32;
            }
        }
    }
    (qcoeff, dqcoeff, (eob + 1) as u16)
}

fn ref_quantize_fp(
    coeff: &[i32],
    round: [i16; 2],
    quant: [i16; 2],
    dequant: [i16; 2],
    scan: &[i16],
    qm: &[u8],
    iqm: &[u8],
    log_scale: i32,
    highbd: bool,
) -> (Vec<i32>, Vec<i32>, u16) {
    let n = coeff.len();
    let mut qcoeff = vec![0i32; n];
    let mut dqcoeff = vec![0i32; n];
    let mut eob: i32 = -1;
    let shift = 16 - log_scale;

    for (i, &rc_i16) in scan.iter().enumerate() {
        let rc = rc_i16 as usize;
        let idx = usize::from(rc != 0);
        let c = coeff[rc];
        let sign = if c < 0 { -1 } else { 0 };
        let abs_c = i64::from((c ^ sign).wrapping_sub(sign));
        let wt = i64::from(qm[rc]);
        let thresh = i64::from(i32::from(dequant[idx]) << (AOM_QM_BITS - (1 + log_scale)));
        if abs_c * wt >= thresh {
            let r = i64::from(log_scaled(round[idx], log_scale));
            let tmp = if highbd {
                abs_c + r
            } else {
                (abs_c + r).clamp(i64::from(i16::MIN), i64::from(i16::MAX))
            };
            let abs_q = ((tmp * i64::from(quant[idx]) * wt) >> (shift + AOM_QM_BITS)) as i32;
            let deq = (i32::from(dequant[idx]) * i32::from(iqm[rc]) + AOM_QM_HALF) >> AOM_QM_BITS;
            let abs_dq = abs_q.wrapping_mul(deq) >> log_scale;
            qcoeff[rc] = (abs_q ^ sign).wrapping_sub(sign);
            dqcoeff[rc] = (abs_dq ^ sign).wrapping_sub(sign);
            if abs_q != 0 {
                eob = i as i32;
            }
        }
    }
    (qcoeff, dqcoeff, (eob + 1) as u16)
}

fn gen_inputs(n: usize, case_id: u64, highbd: bool) -> (Vec<i32>, Vec<u8>, Vec<u8>) {
    let mut s = case_id.wrapping_mul(0x517c_c1b7_2722_0a95) ^ (n as u64);
    let mut next = || {
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        s
    };
    let mut coeff = Vec::with_capacity(n);
    let mut qm = Vec::with_capacity(n);
    let mut iqm = Vec::with_capacity(n);
    for i in 0..n {
        let r = next();
        let c = match case_id % 8 {
            0 => 0,                                                   // all zero
            1 => if i == 0 { 1234 } else { 0 },                       // DC only
            2 => ((r >> 48) as i16 as i32) / 4,                       // dense low/mid
            3 => if (r & 7) == 0 { ((r >> 44) as i32) - 524_288 } else { 0 }, // sparse high
            4 => {
                // Boundary values near threshold and zero
                let small = ((r >> 56) as i8) as i32;
                small * 3
            }
            5 => {
                // Exact FAST_I32_COEFF_LIMIT boundaries: (1<<21)-1, 1<<21, and negatives
                match i % 6 {
                    0 => (1 << 21) - 1,
                    1 => 1 << 21,
                    2 => -((1 << 21) - 1),
                    3 => -(1 << 21),
                    4 => i32::from(i16::MAX),
                    _ => i32::from(i16::MIN),
                }
            }
            6 => {
                // Extreme signed boundaries including i32::MIN and i32::MAX
                match i % 5 {
                    0 => i32::MIN,
                    1 => i32::MAX,
                    2 => i32::MIN + 1,
                    3 => 0,
                    _ => -1,
                }
            }
            _ => {
                // Extreme out-of-range coefficients for highbd i64 fallback (> 1 << 21)
                if highbd && (i % 11 == 0) {
                    if (r & 1) == 0 { 3_500_000 } else { -3_500_000 }
                } else {
                    ((r >> 45) as i32) - 262_144
                }
            }
        };
        coeff.push(c);
        qm.push(16 + ((next() >> 56) as u8 % 220));
        iqm.push(16 + ((next() >> 56) as u8 % 220));
    }
    (coeff, qm, iqm)
}

#[test]
fn quantize_b_qmatrix_parity_all_sizes_and_scales() {
    let sizes = [0usize, 1, 4, 7, 8, 9, 15, 16, 64, 256, 1024];
    let param_sets: &[([i16; 2], [i16; 2], [i16; 2], [i16; 2], [i16; 2])] = &[
        // Standard positive quantization parameters
        ([120, 145], [88, 97], [16384, 11231], [8192, 12288], [192, 240]),
        // Negative `quant` (as produced by libaom's `invert_quant`) + mixed signs
        ([120, 145], [88, 97], [-16384, -11231], [8192, 12288], [192, 240]),
        ([-64, 80], [-40, 48], [-32768, 12000], [-4096, 8192], [-192, 240]),
        // Zero-boundary parameters
        ([0, 0], [0, 0], [0, -1], [0, 1], [0, 1]),
    ];

    for &(zbin, round, quant, quant_shift, dequant) in param_sets {
        for &highbd in &[false, true] {
            for &n in &sizes {
                for &log_scale in &[0i32, 1, 2] {
                    for case_id in 0..8u64 {
                        let (coeff, qm, iqm) =
                            gen_inputs(n, case_id + (log_scale as u64) * 17, highbd);
                        let (scan, iscan) = make_scan_and_iscan(n, case_id ^ (n as u64));

                        let (ref_qc, ref_dqc, ref_eob) = ref_quantize_b(
                            &coeff,
                            zbin,
                            round,
                            quant,
                            quant_shift,
                            dequant,
                            &scan,
                            &qm,
                            &iqm,
                            log_scale,
                            highbd,
                        );

                        // Poison output buffers to ensure every slot is written.
                        let mut got_qc = vec![0x5A5A_5A5Ai32; n];
                        let mut got_dqc = vec![-0x3C3C_3C3Ci32; n];
                        let mut got_eob = 0xFFFFu16;

                        unsafe {
                            if highbd {
                                aom_highbd_quantize_b_helper_c(
                                    coeff.as_ptr(),
                                    n as isize,
                                    zbin.as_ptr(),
                                    round.as_ptr(),
                                    quant.as_ptr(),
                                    quant_shift.as_ptr(),
                                    got_qc.as_mut_ptr(),
                                    got_dqc.as_mut_ptr(),
                                    dequant.as_ptr(),
                                    &raw mut got_eob,
                                    scan.as_ptr(),
                                    iscan.as_ptr(),
                                    qm.as_ptr(),
                                    iqm.as_ptr(),
                                    log_scale,
                                );
                            } else {
                                aom_quantize_b_helper_c(
                                    coeff.as_ptr(),
                                    n as isize,
                                    zbin.as_ptr(),
                                    round.as_ptr(),
                                    quant.as_ptr(),
                                    quant_shift.as_ptr(),
                                    got_qc.as_mut_ptr(),
                                    got_dqc.as_mut_ptr(),
                                    dequant.as_ptr(),
                                    &raw mut got_eob,
                                    scan.as_ptr(),
                                    iscan.as_ptr(),
                                    qm.as_ptr(),
                                    iqm.as_ptr(),
                                    log_scale,
                                );
                            }
                        }

                        assert_eq!(
                            got_eob, ref_eob,
                            "eob mismatch highbd={highbd} n={n} ls={log_scale} case={case_id} quant={quant:?}"
                        );
                        assert_eq!(
                            got_qc, ref_qc,
                            "qcoeff mismatch highbd={highbd} n={n} ls={log_scale} case={case_id} quant={quant:?}"
                        );
                        assert_eq!(
                            got_dqc, ref_dqc,
                            "dqcoeff mismatch highbd={highbd} n={n} ls={log_scale} case={case_id} quant={quant:?}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn quantize_fp_qmatrix_parity_all_sizes_and_scales() {
    use aom::av1::encoder::av1_quantize::{av1_highbd_quantize_fp_facade, av1_quantize_fp_facade};
    use aom::av1::encoder::types::{MACROBLOCK_PLANE, QUANT_PARAM};
    use aom::types::SCAN_ORDER;

    let sizes = [0usize, 1, 4, 7, 8, 9, 15, 16, 64, 256, 1024];
    let zbin = [120i16, 145];
    let quant_shift = [8192i16, 12288];
    let param_sets: &[([i16; 2], [i16; 2], [i16; 2])] = &[
        ([110, 130], [14000, 9876], [176, 224]),
        ([110, 130], [-14000, -9876], [176, 224]),
        ([-64, 64], [-32768, 16384], [-176, 224]),
        ([0, 0], [0, -1], [0, 1]),
    ];

    for &(round, quant, dequant) in param_sets {
        for &highbd in &[false, true] {
            for &n in &sizes {
                for &log_scale in &[0i32, 1, 2] {
                    for case_id in 0..8u64 {
                        let (coeff, qm, iqm) =
                            gen_inputs(n, case_id + 100 + (log_scale as u64) * 31, highbd);
                        let (scan, iscan) = make_scan_and_iscan(n, case_id ^ (n as u64) ^ 0x55AA);

                        let (ref_qc, ref_dqc, ref_eob) = ref_quantize_fp(
                            &coeff, round, quant, dequant, &scan, &qm, &iqm, log_scale, highbd,
                        );

                        let mut got_qc = vec![0x5A5A_5A5Ai32; n];
                        let mut got_dqc = vec![-0x3C3C_3C3Ci32; n];
                        let mut got_eob = 0xFFFFu16;

                        unsafe {
                            let mut plane: MACROBLOCK_PLANE = core::mem::zeroed();
                            plane.zbin_QTX = zbin.as_ptr();
                            plane.round_fp_QTX = round.as_ptr();
                            plane.quant_fp_QTX = quant.as_ptr();
                            plane.quant_shift_QTX = quant_shift.as_ptr();
                            plane.dequant_QTX = dequant.as_ptr();

                            let mut sc: SCAN_ORDER = core::mem::zeroed();
                            sc.scan = scan.as_ptr();
                            sc.iscan = iscan.as_ptr();

                            let mut qp: QUANT_PARAM = core::mem::zeroed();
                            qp.log_scale = log_scale;
                            qp.qmatrix = qm.as_ptr();
                            qp.iqmatrix = iqm.as_ptr();

                            if highbd {
                                av1_highbd_quantize_fp_facade(
                                    coeff.as_ptr(),
                                    n as isize,
                                    &raw const plane,
                                    got_qc.as_mut_ptr(),
                                    got_dqc.as_mut_ptr(),
                                    &raw mut got_eob,
                                    &raw const sc,
                                    &raw const qp,
                                );
                            } else {
                                av1_quantize_fp_facade(
                                    coeff.as_ptr(),
                                    n as isize,
                                    &raw const plane,
                                    got_qc.as_mut_ptr(),
                                    got_dqc.as_mut_ptr(),
                                    &raw mut got_eob,
                                    &raw const sc,
                                    &raw const qp,
                                );
                            }
                        }

                        assert_eq!(
                            got_eob, ref_eob,
                            "fp eob mismatch highbd={highbd} n={n} ls={log_scale} case={case_id} quant={quant:?}"
                        );
                        assert_eq!(
                            got_qc, ref_qc,
                            "fp qcoeff mismatch highbd={highbd} n={n} ls={log_scale} case={case_id} quant={quant:?}"
                        );
                        assert_eq!(
                            got_dqc, ref_dqc,
                            "fp dqcoeff mismatch highbd={highbd} n={n} ls={log_scale} case={case_id} quant={quant:?}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn forced_scalar_mask_zero_runs_full_quantize_parity_in_subprocess() {
    if std::env::var("FERRISMA_FAST_PATHS_FORCED_SCALAR").ok().as_deref() == Some("1") {
        return;
    }
    let exe = std::env::current_exe().expect("current_exe");
    for test_name in [
        "quantize_b_qmatrix_parity_all_sizes_and_scales",
        "quantize_fp_qmatrix_parity_all_sizes_and_scales",
    ] {
        let status = std::process::Command::new(&exe)
            .arg("--exact")
            .arg(test_name)
            .env("FERRISMA_FAST_PATHS_FORCED_SCALAR", "1")
            .env("AOM_SIMD_CAPS_MASK", "0")
            .env_remove("AOM_SIMD_CAPS")
            .status()
            .expect("spawn forced-scalar parity subprocess");
        assert!(
            status.success(),
            "forced-scalar parity test {test_name} failed under AOM_SIMD_CAPS_MASK=0"
        );
    }
}
