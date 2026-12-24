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

/*!\file
 * \brief This file has the implementation details of the grain table.
 *
 * The file format is an ascii representation for readability and
 * editability. Array parameters are separated from the non-array
 * parameters and prefixed with a few characters to make for easy
 * localization with a parameter set. Each entry is prefixed with "E"
 * and the other parameters are only specified if "update-parms" is
 * non-zero.
 *
 * filmgrn1
 * E <start-time> <end-time> <apply-grain> <random-seed> <update-parms>
 *  p <ar_coeff_lag> <ar_coeff_shift> <grain_scale_shift> ...
 *  sY <num_y_points> <point_0_x> <point_0_y> ...
 *  sCb <num_cb_points> <point_0_x> <point_0_y> ...
 *  sCr <num_cr_points> <point_0_x> <point_0_y> ...
 *  cY <ar_coeff_y_0> ....
 *  cCb <ar_coeff_cb_0> ....
 *  cCr <ar_coeff_cr_0> ....
 * E <start-time> ...
 */

// Ported from upstream/aom/aom_dsp/grain_table.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_mem::aom_mem::{aom_free, aom_malloc};
use crate::types::*;
use libc::{fclose, feof, fgetc, fopen, fprintf, fread, fscanf, fwrite, memcmp, memset, ungetc};

static kFileMagic: [core::ffi::c_char; 8] = [
    'f' as i32 as core::ffi::c_char,
    'i' as i32 as core::ffi::c_char,
    'l' as i32 as core::ffi::c_char,
    'm' as i32 as core::ffi::c_char,
    'g' as i32 as core::ffi::c_char,
    'r' as i32 as core::ffi::c_char,
    'n' as i32 as core::ffi::c_char,
    '1' as i32 as core::ffi::c_char,
];
unsafe extern "C-unwind" fn grain_table_entry_read(
    file: *mut FILE,
    error_info: *mut aom_internal_error_info,
    entry: *mut aom_film_grain_table_entry_t,
) {
    let pars: *mut aom_film_grain_t = &raw mut (*entry).params;
    let mut num_read: i32 = fscanf(
        file,
        b"E %lld %lld %d %hd %d\n\0" as *const u8 as *const core::ffi::c_char,
        &raw mut (*entry).start_time as *mut i64,
        &raw mut (*entry).end_time as *mut i64,
        &raw mut (*pars).apply_grain as *mut i32,
        &raw mut (*pars).random_seed as *mut u16,
        &raw mut (*pars).update_parameters as *mut i32,
    );
    if num_read == 0 && feof(file) != 0 {
        return;
    }
    if num_read != 5 {
        aom_internal_error(
            error_info,
            AOM_CODEC_ERROR,
            b"Unable to read entry header. Read %d != 5\0" as *const u8 as *const core::ffi::c_char,
            num_read,
        );
    }
    if (*pars).update_parameters != 0 {
        num_read = fscanf(
            file,
            b"p %d %d %d %d %d %d %d %d %d %d %d %d\n\0" as *const u8 as *const core::ffi::c_char,
            &raw mut (*pars).ar_coeff_lag as *mut i32,
            &raw mut (*pars).ar_coeff_shift as *mut i32,
            &raw mut (*pars).grain_scale_shift as *mut i32,
            &raw mut (*pars).scaling_shift as *mut i32,
            &raw mut (*pars).chroma_scaling_from_luma as *mut i32,
            &raw mut (*pars).overlap_flag as *mut i32,
            &raw mut (*pars).cb_mult as *mut i32,
            &raw mut (*pars).cb_luma_mult as *mut i32,
            &raw mut (*pars).cb_offset as *mut i32,
            &raw mut (*pars).cr_mult as *mut i32,
            &raw mut (*pars).cr_luma_mult as *mut i32,
            &raw mut (*pars).cr_offset as *mut i32,
        );
        if num_read != 12 {
            aom_internal_error(
                error_info,
                AOM_CODEC_ERROR,
                b"Unable to read entry params. Read %d != 12\0" as *const u8
                    as *const core::ffi::c_char,
                num_read,
            );
        }
        if 1 != fscanf(
            file,
            b"\tsY %d \0" as *const u8 as *const core::ffi::c_char,
            &raw mut (*pars).num_y_points as *mut i32,
        ) {
            aom_internal_error(
                error_info,
                AOM_CODEC_ERROR,
                b"Unable to read num y points\0" as *const u8 as *const core::ffi::c_char,
            );
        }
        let mut i: i32 = 0;
        while i < (*pars).num_y_points {
            if 2 != fscanf(
                file,
                b"%d %d\0" as *const u8 as *const core::ffi::c_char,
                &raw mut *(*((*pars).scaling_points_y).as_mut_ptr().offset(i as isize))
                    .as_mut_ptr()
                    .offset(0) as *mut i32,
                &raw mut *(*((*pars).scaling_points_y).as_mut_ptr().offset(i as isize))
                    .as_mut_ptr()
                    .offset(1) as *mut i32,
            ) {
                aom_internal_error(
                    error_info,
                    AOM_CODEC_ERROR,
                    b"Unable to read y scaling points\0" as *const u8 as *const core::ffi::c_char,
                );
            }
            i += 1;
        }
        if 1 != fscanf(
            file,
            b"\n\tsCb %d\0" as *const u8 as *const core::ffi::c_char,
            &raw mut (*pars).num_cb_points as *mut i32,
        ) {
            aom_internal_error(
                error_info,
                AOM_CODEC_ERROR,
                b"Unable to read num cb points\0" as *const u8 as *const core::ffi::c_char,
            );
        }
        let mut i_0: i32 = 0;
        while i_0 < (*pars).num_cb_points {
            if 2 != fscanf(
                file,
                b"%d %d\0" as *const u8 as *const core::ffi::c_char,
                &raw mut *(*((*pars).scaling_points_cb)
                    .as_mut_ptr()
                    .offset(i_0 as isize))
                .as_mut_ptr()
                .offset(0) as *mut i32,
                &raw mut *(*((*pars).scaling_points_cb)
                    .as_mut_ptr()
                    .offset(i_0 as isize))
                .as_mut_ptr()
                .offset(1) as *mut i32,
            ) {
                aom_internal_error(
                    error_info,
                    AOM_CODEC_ERROR,
                    b"Unable to read cb scaling points\0" as *const u8 as *const core::ffi::c_char,
                );
            }
            i_0 += 1;
        }
        if 1 != fscanf(
            file,
            b"\n\tsCr %d\0" as *const u8 as *const core::ffi::c_char,
            &raw mut (*pars).num_cr_points as *mut i32,
        ) {
            aom_internal_error(
                error_info,
                AOM_CODEC_ERROR,
                b"Unable to read num cr points\0" as *const u8 as *const core::ffi::c_char,
            );
        }
        let mut i_1: i32 = 0;
        while i_1 < (*pars).num_cr_points {
            if 2 != fscanf(
                file,
                b"%d %d\0" as *const u8 as *const core::ffi::c_char,
                &raw mut *(*((*pars).scaling_points_cr)
                    .as_mut_ptr()
                    .offset(i_1 as isize))
                .as_mut_ptr()
                .offset(0) as *mut i32,
                &raw mut *(*((*pars).scaling_points_cr)
                    .as_mut_ptr()
                    .offset(i_1 as isize))
                .as_mut_ptr()
                .offset(1) as *mut i32,
            ) {
                aom_internal_error(
                    error_info,
                    AOM_CODEC_ERROR,
                    b"Unable to read cr scaling points\0" as *const u8 as *const core::ffi::c_char,
                );
            }
            i_1 += 1;
        }
        if fscanf(file, b"\n\tcY\0" as *const u8 as *const core::ffi::c_char) != 0 {
            aom_internal_error(
                error_info,
                AOM_CODEC_ERROR,
                b"Unable to read Y coeffs header (cY)\0" as *const u8 as *const core::ffi::c_char,
            );
        }
        let n: i32 = 2 * (*pars).ar_coeff_lag * ((*pars).ar_coeff_lag + 1);
        let mut i_2: i32 = 0;
        while i_2 < n {
            if 1 != fscanf(
                file,
                b"%d\0" as *const u8 as *const core::ffi::c_char,
                &raw mut *((*pars).ar_coeffs_y).as_mut_ptr().offset(i_2 as isize) as *mut i32,
            ) {
                aom_internal_error(
                    error_info,
                    AOM_CODEC_ERROR,
                    b"Unable to read Y coeffs\0" as *const u8 as *const core::ffi::c_char,
                );
            }
            i_2 += 1;
        }
        if fscanf(file, b"\n\tcCb\0" as *const u8 as *const core::ffi::c_char) != 0 {
            aom_internal_error(
                error_info,
                AOM_CODEC_ERROR,
                b"Unable to read Cb coeffs header (cCb)\0" as *const u8 as *const core::ffi::c_char,
            );
        }
        let mut i_3: i32 = 0;
        while i_3 <= n {
            if 1 != fscanf(
                file,
                b"%d\0" as *const u8 as *const core::ffi::c_char,
                &raw mut *((*pars).ar_coeffs_cb).as_mut_ptr().offset(i_3 as isize) as *mut i32,
            ) {
                aom_internal_error(
                    error_info,
                    AOM_CODEC_ERROR,
                    b"Unable to read Cb coeffs\0" as *const u8 as *const core::ffi::c_char,
                );
            }
            i_3 += 1;
        }
        if fscanf(file, b"\n\tcCr\0" as *const u8 as *const core::ffi::c_char) != 0 {
            aom_internal_error(
                error_info,
                AOM_CODEC_ERROR,
                b"Unable read to Cr coeffs header (cCr)\0" as *const u8 as *const core::ffi::c_char,
            );
        }
        let mut i_4: i32 = 0;
        while i_4 <= n {
            if 1 != fscanf(
                file,
                b"%d\0" as *const u8 as *const core::ffi::c_char,
                &raw mut *((*pars).ar_coeffs_cr).as_mut_ptr().offset(i_4 as isize) as *mut i32,
            ) {
                aom_internal_error(
                    error_info,
                    AOM_CODEC_ERROR,
                    b"Unable to read Cr coeffs\0" as *const u8 as *const core::ffi::c_char,
                );
            }
            i_4 += 1;
        }
        fscanf(file, b"\n\0" as *const u8 as *const core::ffi::c_char);
    }
}
unsafe extern "C-unwind" fn grain_table_entry_write(
    file: *mut FILE,
    entry: *mut aom_film_grain_table_entry_t,
) {
    let pars: *const aom_film_grain_t = &raw mut (*entry).params;
    fprintf(
        file,
        b"E %lld %lld %d %d %d\n\0" as *const u8 as *const core::ffi::c_char,
        (*entry).start_time,
        (*entry).end_time,
        (*pars).apply_grain,
        (*pars).random_seed as i32,
        (*pars).update_parameters,
    );
    if (*pars).update_parameters != 0 {
        fprintf(
            file,
            b"\tp %d %d %d %d %d %d %d %d %d %d %d %d\n\0" as *const u8 as *const core::ffi::c_char,
            (*pars).ar_coeff_lag,
            (*pars).ar_coeff_shift,
            (*pars).grain_scale_shift,
            (*pars).scaling_shift,
            (*pars).chroma_scaling_from_luma,
            (*pars).overlap_flag,
            (*pars).cb_mult,
            (*pars).cb_luma_mult,
            (*pars).cb_offset,
            (*pars).cr_mult,
            (*pars).cr_luma_mult,
            (*pars).cr_offset,
        );
        fprintf(
            file,
            b"\tsY %d \0" as *const u8 as *const core::ffi::c_char,
            (*pars).num_y_points,
        );
        let mut i: i32 = 0;
        while i < (*pars).num_y_points {
            fprintf(
                file,
                b" %d %d\0" as *const u8 as *const core::ffi::c_char,
                (*pars).scaling_points_y[i as usize][0],
                (*pars).scaling_points_y[i as usize][1],
            );
            i += 1;
        }
        fprintf(
            file,
            b"\n\tsCb %d\0" as *const u8 as *const core::ffi::c_char,
            (*pars).num_cb_points,
        );
        let mut i_0: i32 = 0;
        while i_0 < (*pars).num_cb_points {
            fprintf(
                file,
                b" %d %d\0" as *const u8 as *const core::ffi::c_char,
                (*pars).scaling_points_cb[i_0 as usize][0],
                (*pars).scaling_points_cb[i_0 as usize][1],
            );
            i_0 += 1;
        }
        fprintf(
            file,
            b"\n\tsCr %d\0" as *const u8 as *const core::ffi::c_char,
            (*pars).num_cr_points,
        );
        let mut i_1: i32 = 0;
        while i_1 < (*pars).num_cr_points {
            fprintf(
                file,
                b" %d %d\0" as *const u8 as *const core::ffi::c_char,
                (*pars).scaling_points_cr[i_1 as usize][0],
                (*pars).scaling_points_cr[i_1 as usize][1],
            );
            i_1 += 1;
        }
        fprintf(file, b"\n\tcY\0" as *const u8 as *const core::ffi::c_char);
        let n: i32 = 2 * (*pars).ar_coeff_lag * ((*pars).ar_coeff_lag + 1);
        let mut i_2: i32 = 0;
        while i_2 < n {
            fprintf(
                file,
                b" %d\0" as *const u8 as *const core::ffi::c_char,
                (*pars).ar_coeffs_y[i_2 as usize],
            );
            i_2 += 1;
        }
        fprintf(file, b"\n\tcCb\0" as *const u8 as *const core::ffi::c_char);
        let mut i_3: i32 = 0;
        while i_3 <= n {
            fprintf(
                file,
                b" %d\0" as *const u8 as *const core::ffi::c_char,
                (*pars).ar_coeffs_cb[i_3 as usize],
            );
            i_3 += 1;
        }
        fprintf(file, b"\n\tcCr\0" as *const u8 as *const core::ffi::c_char);
        let mut i_4: i32 = 0;
        while i_4 <= n {
            fprintf(
                file,
                b" %d\0" as *const u8 as *const core::ffi::c_char,
                (*pars).ar_coeffs_cr[i_4 as usize],
            );
            i_4 += 1;
        }
        fprintf(file, b"\n\0" as *const u8 as *const core::ffi::c_char);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_film_grain_table_append"
)]
pub unsafe extern "C-unwind" fn aom_film_grain_table_append(
    t: *mut aom_film_grain_table_t,
    time_stamp: i64,
    end_time: i64,
    grain: *const aom_film_grain_t,
) {
    if ((*t).tail).is_null()
        || memcmp(
            grain as *const core::ffi::c_void,
            &raw mut (*(*t).tail).params as *mut aom_film_grain_t as *const core::ffi::c_void,
            ::core::mem::size_of::<aom_film_grain_t>() as usize,
        ) != 0
    {
        let new_tail: *mut aom_film_grain_table_entry_t =
            aom_malloc(::core::mem::size_of::<aom_film_grain_table_entry_t>() as usize)
                as *mut aom_film_grain_table_entry_t;
        if new_tail.is_null() {
            return;
        }
        memset(
            new_tail as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<aom_film_grain_table_entry_t>() as usize,
        );
        if !((*t).tail).is_null() {
            (*(*t).tail).next = new_tail as *mut aom_film_grain_table_entry_t;
        }
        if ((*t).head).is_null() {
            (*t).head = new_tail;
        }
        (*t).tail = new_tail;
        (*new_tail).start_time = time_stamp;
        (*new_tail).end_time = end_time;
        (*new_tail).params = *grain;
    } else {
        (*(*t).tail).end_time = if (*(*t).tail).end_time > end_time {
            (*(*t).tail).end_time
        } else {
            end_time
        };
        (*(*t).tail).start_time = if (*(*t).tail).start_time < time_stamp {
            (*(*t).tail).start_time
        } else {
            time_stamp
        };
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_film_grain_table_lookup"
)]
pub unsafe extern "C-unwind" fn aom_film_grain_table_lookup(
    t: *mut aom_film_grain_table_t,
    time_stamp: i64,
    end_time: i64,
    erase: i32,
    grain: *mut aom_film_grain_t,
) -> i32 {
    let mut entry: *mut aom_film_grain_table_entry_t = (*t).head;
    let mut prev_entry: *mut aom_film_grain_table_entry_t = 0 as *mut aom_film_grain_table_entry_t;
    let random_seed: u16 = (if !grain.is_null() {
        (*grain).random_seed as i32
    } else {
        0
    }) as u16;
    if !grain.is_null() {
        memset(
            grain as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<aom_film_grain_t>() as usize,
        );
    }
    while !entry.is_null() {
        let next: *mut aom_film_grain_table_entry_t =
            (*entry).next as *mut aom_film_grain_table_entry_t;
        if time_stamp >= (*entry).start_time && time_stamp < (*entry).end_time {
            if !grain.is_null() {
                *grain = (*entry).params;
                if time_stamp != 0 as i64 {
                    (*grain).random_seed = random_seed;
                }
            }
            if erase == 0 {
                return 1;
            }
            let entry_end_time: i64 = (*entry).end_time;
            if time_stamp <= (*entry).start_time && end_time >= (*entry).end_time {
                if (*t).tail == entry {
                    (*t).tail = prev_entry;
                }
                if !prev_entry.is_null() {
                    (*prev_entry).next = (*entry).next;
                } else {
                    (*t).head = (*entry).next as *mut aom_film_grain_table_entry_t;
                }
                aom_free(entry as *mut core::ffi::c_void);
            } else if time_stamp <= (*entry).start_time && end_time < (*entry).end_time {
                (*entry).start_time = end_time;
            } else if time_stamp > (*entry).start_time && end_time >= (*entry).end_time {
                (*entry).end_time = time_stamp;
            } else {
                let new_entry: *mut aom_film_grain_table_entry_t =
                    aom_malloc(::core::mem::size_of::<aom_film_grain_table_entry_t>() as usize)
                        as *mut aom_film_grain_table_entry_t;
                if new_entry.is_null() {
                    return 0;
                }
                (*new_entry).next = (*entry).next;
                (*new_entry).start_time = end_time;
                (*new_entry).end_time = (*entry).end_time;
                (*new_entry).params = (*entry).params;
                (*entry).next = new_entry as *mut aom_film_grain_table_entry_t;
                (*entry).end_time = time_stamp;
                if (*t).tail == entry {
                    (*t).tail = new_entry;
                }
            }
            if end_time > entry_end_time {
                aom_film_grain_table_lookup(
                    t,
                    entry_end_time,
                    end_time,
                    1,
                    0 as *mut aom_film_grain_t,
                );
            }
            return 1;
        }
        prev_entry = entry;
        entry = next;
    }
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_film_grain_table_read"
)]
pub unsafe extern "C-unwind" fn aom_film_grain_table_read(
    t: *mut aom_film_grain_table_t,
    filename: *const core::ffi::c_char,
    error_info: *mut aom_internal_error_info,
) -> aom_codec_err_t {
    let file: *mut FILE =
        fopen(filename, b"rb\0" as *const u8 as *const core::ffi::c_char) as *mut FILE;
    (*error_info).error_code = AOM_CODEC_OK;
    if file.is_null() {
        (*error_info).error_code = AOM_CODEC_ERROR;
        return AOM_CODEC_ERROR;
    }
    (*error_info).setjmp = 1;
    match crate::jump::scope((((*error_info).jmp).as_mut_ptr()).cast(), || {
        let mut magic: [core::ffi::c_char; 9] = [0; 9];
        if fread(
            magic.as_mut_ptr() as *mut core::ffi::c_void,
            9 as usize,
            1 as usize,
            file,
        ) == 0
            || memcmp(
                magic.as_mut_ptr() as *const core::ffi::c_void,
                core::ptr::addr_of!(kFileMagic).cast::<core::ffi::c_char>()
                    as *const core::ffi::c_void,
                8 as usize,
            ) != 0
        {
            aom_internal_error(
                error_info,
                AOM_CODEC_ERROR,
                b"Unable to read (or invalid) file magic\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
        let mut prev_entry: *mut aom_film_grain_table_entry_t =
            0 as *mut aom_film_grain_table_entry_t;
        loop {
            let c: i32 = fgetc(file);
            if c == libc::EOF {
                break;
            }
            ungetc(c, file);
            let entry: *mut aom_film_grain_table_entry_t =
                aom_malloc(::core::mem::size_of::<aom_film_grain_table_entry_t>() as usize)
                    as *mut aom_film_grain_table_entry_t;
            if entry.is_null() {
                aom_internal_error(
                    error_info,
                    AOM_CODEC_MEM_ERROR,
                    b"Unable to allocate grain table entry\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
            memset(
                entry as *mut core::ffi::c_void,
                0,
                ::core::mem::size_of::<aom_film_grain_table_entry_t>() as usize,
            );
            (*entry).next = 0 as *mut aom_film_grain_table_entry_t;
            if !prev_entry.is_null() {
                (*prev_entry).next = entry as *mut aom_film_grain_table_entry_t;
            }
            if ((*t).head).is_null() {
                (*t).head = entry;
            }
            (*t).tail = entry;
            prev_entry = entry;
            grain_table_entry_read(file, error_info, entry);
        }
    }) {
        Some(()) | None => (),
    }
    fclose(file);
    (*error_info).setjmp = 0;
    return (*error_info).error_code;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_film_grain_table_write"
)]
pub unsafe extern "C-unwind" fn aom_film_grain_table_write(
    t: *const aom_film_grain_table_t,
    filename: *const core::ffi::c_char,
    error_info: *mut aom_internal_error_info,
) -> aom_codec_err_t {
    let file: *mut FILE =
        fopen(filename, b"wb\0" as *const u8 as *const core::ffi::c_char) as *mut FILE;
    (*error_info).error_code = AOM_CODEC_OK;
    if file.is_null() {
        (*error_info).error_code = AOM_CODEC_ERROR;
        return AOM_CODEC_ERROR;
    }
    (*error_info).setjmp = 1;
    match crate::jump::scope((((*error_info).jmp).as_mut_ptr()).cast(), || {
        if fwrite(
            core::ptr::addr_of!(kFileMagic).cast::<core::ffi::c_char>() as *const core::ffi::c_void,
            8 as usize,
            1 as usize,
            file,
        ) == 0
        {
            aom_internal_error(
                error_info,
                AOM_CODEC_ERROR,
                b"Unable to write file magic\0" as *const u8 as *const core::ffi::c_char,
            );
        }
        fprintf(file, b"\n\0" as *const u8 as *const core::ffi::c_char);
        let mut entry: *mut aom_film_grain_table_entry_t = (*t).head;
        while !entry.is_null() {
            grain_table_entry_write(file, entry);
            entry = (*entry).next as *mut aom_film_grain_table_entry_t;
        }
    }) {
        Some(()) | None => (),
    }
    fclose(file);
    (*error_info).setjmp = 0;
    return (*error_info).error_code;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_film_grain_table_free"
)]
pub unsafe extern "C-unwind" fn aom_film_grain_table_free(t: *mut aom_film_grain_table_t) {
    let mut entry: *mut aom_film_grain_table_entry_t = (*t).head;
    while !entry.is_null() {
        let next: *mut aom_film_grain_table_entry_t =
            (*entry).next as *mut aom_film_grain_table_entry_t;
        aom_free(entry as *mut core::ffi::c_void);
        entry = next;
    }
    memset(
        t as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<aom_film_grain_table_t>() as usize,
    );
}
