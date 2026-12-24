/*
 * Copyright (c) 2020, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/common/args_helper.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;
use libc::{snprintf, strcmp, strlen, strncmp, strtoll, strtoull};

extern "C-unwind" fn arg_init(argv: *mut *mut core::ffi::c_char) -> arg {
    let mut a: arg = arg {
        argv: 0 as *mut *mut core::ffi::c_char,
        name: 0 as *const core::ffi::c_char,
        val: 0 as *const core::ffi::c_char,
        argv_step: 0,
        def: 0 as *const arg_def,
    };
    a.argv = argv;
    a.argv_step = 1 as u32;
    a.name = 0 as *const core::ffi::c_char;
    a.val = 0 as *const core::ffi::c_char;
    a.def = 0 as *const arg_def;
    return a;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_arg_match_helper")]
pub unsafe extern "C-unwind" fn arg_match_helper(
    arg_: *mut arg,
    def: *const arg_def,
    argv: *mut *mut core::ffi::c_char,
    err_msg: *mut core::ffi::c_char,
) -> i32 {
    let mut arg: arg = arg {
        argv: 0 as *mut *mut core::ffi::c_char,
        name: 0 as *const core::ffi::c_char,
        val: 0 as *const core::ffi::c_char,
        argv_step: 0,
        def: 0 as *const arg_def,
    };
    if !err_msg.is_null() {
        *err_msg.offset(0) = '\0' as i32 as core::ffi::c_char;
    }
    if cfg!(debug_assertions) as i32 != 0
        && !((*def).has_val == 0 || (*def).has_val == 1 || (*def).has_val == -1)
    {
        crate::platform::ferrisma_assert_fail(
            b"def->has_val == 0 || def->has_val == 1 || def->has_val == -1\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/common/args_helper.c\0" as *const u8 as *const core::ffi::c_char,
            39 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"arg_match_helper\0"))
                .as_ptr(),
        );
    } else {
    };
    if (*argv.offset(0)).is_null() || *(*argv.offset(0)).offset(0) as i32 != '-' as i32 {
        return 0;
    }
    arg = arg_init(argv);
    if !((*def).short_name).is_null()
        && strcmp((*(arg.argv).offset(0)).offset(1), (*def).short_name) == 0
    {
        arg.name = (*(arg.argv).offset(0)).offset(1);
        arg.val = if (*def).has_val != 0 {
            *(arg.argv).offset(1)
        } else {
            0 as *mut core::ffi::c_char
        };
        arg.argv_step = (if (*def).has_val != 0 { 2 } else { 1 }) as u32;
    } else if !((*def).long_name).is_null() {
        let name_len: usize = strlen((*def).long_name) as usize;
        if *(*(arg.argv).offset(0)).offset(1) as i32 == '-' as i32
            && strncmp(
                (*(arg.argv).offset(0)).offset(2),
                (*def).long_name,
                name_len,
            ) == 0
            && (*(*(arg.argv).offset(0)).offset(name_len.wrapping_add(2 as usize) as isize) as i32
                == '=' as i32
                || *(*(arg.argv).offset(0)).offset(name_len.wrapping_add(2 as usize) as isize)
                    as i32
                    == '\0' as i32)
        {
            arg.name = (*(arg.argv).offset(0)).offset(2);
            arg.val = if *(arg.name).offset(name_len as isize) as i32 == '=' as i32 {
                (arg.name).offset(name_len as isize).offset(1)
            } else {
                0 as *const core::ffi::c_char
            };
            arg.argv_step = 1 as u32;
        }
    }
    if !(arg.name).is_null() {
        if (*def).has_val == -1 {
            arg.def = def as *const arg_def;
            *arg_ = arg;
            return 1;
        }
        if (arg.val).is_null() && (*def).has_val != 0 {
            if !err_msg.is_null() {
                snprintf(
                    err_msg,
                    ARG_ERR_MSG_MAX_LEN as usize,
                    b"Error: option %s requires argument.\n\0" as *const u8
                        as *const core::ffi::c_char,
                    arg.name,
                );
            }
            return 0;
        }
        if !(arg.val).is_null() && (*def).has_val == 0 {
            if !err_msg.is_null() {
                snprintf(
                    err_msg,
                    ARG_ERR_MSG_MAX_LEN as usize,
                    b"Error: option %s requires no argument.\n\0" as *const u8
                        as *const core::ffi::c_char,
                    arg.name,
                );
            }
            return 0;
        }
        arg.def = def as *const arg_def;
        *arg_ = arg;
        return 1;
    }
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_arg_parse_uint_helper")]
pub unsafe extern "C-unwind" fn arg_parse_uint_helper(
    arg: *const arg,
    err_msg: *mut core::ffi::c_char,
) -> u32 {
    let mut endptr: *mut core::ffi::c_char = 0 as *mut core::ffi::c_char;
    *crate::platform::ferrisma_errno() = 0;
    let rawval: u64 = strtoull((*arg).val, &raw mut endptr, 10);
    let range_err = *crate::platform::ferrisma_errno() == libc::ERANGE;
    if !err_msg.is_null() {
        *err_msg.offset(0) = '\0' as i32 as core::ffi::c_char;
    }
    if *((*arg).val).offset(0) as i32 != '\0' as i32 && *endptr.offset(0) as i32 == '\0' as i32 {
        if !range_err && rawval <= u32::MAX as u64 {
            return rawval as u32;
        }
        if !err_msg.is_null() {
            snprintf(
                err_msg,
                ARG_ERR_MSG_MAX_LEN as usize,
                b"Option %s: Value %llu out of range for unsigned int\n\0" as *const u8
                    as *const core::ffi::c_char,
                (*arg).name,
                rawval,
            );
        }
        return 0 as u32;
    }
    if !err_msg.is_null() {
        snprintf(
            err_msg,
            ARG_ERR_MSG_MAX_LEN as usize,
            b"Option %s: Invalid character '%c'\n\0" as *const u8 as *const core::ffi::c_char,
            (*arg).name,
            *endptr as i32,
        );
    }
    return 0 as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_arg_parse_int_helper")]
pub unsafe extern "C-unwind" fn arg_parse_int_helper(
    arg: *const arg,
    err_msg: *mut core::ffi::c_char,
) -> i32 {
    let mut endptr: *mut core::ffi::c_char = 0 as *mut core::ffi::c_char;
    *crate::platform::ferrisma_errno() = 0;
    let rawval: i64 = strtoll((*arg).val, &raw mut endptr, 10);
    let range_err = *crate::platform::ferrisma_errno() == libc::ERANGE;
    if !err_msg.is_null() {
        *err_msg.offset(0) = '\0' as i32 as core::ffi::c_char;
    }
    if *((*arg).val).offset(0) as i32 != '\0' as i32 && *endptr.offset(0) as i32 == '\0' as i32 {
        if !range_err && rawval >= i32::MIN as i64 && rawval <= i32::MAX as i64 {
            return rawval as i32;
        }
        if !err_msg.is_null() {
            snprintf(
                err_msg,
                ARG_ERR_MSG_MAX_LEN as usize,
                b"Option %s: Value %lld out of range for signed int\n\0" as *const u8
                    as *const core::ffi::c_char,
                (*arg).name,
                rawval,
            );
        }
        return 0;
    }
    if !err_msg.is_null() {
        snprintf(
            err_msg,
            ARG_ERR_MSG_MAX_LEN as usize,
            b"Option %s: Invalid character '%c'\n\0" as *const u8 as *const core::ffi::c_char,
            (*arg).name,
            *endptr as i32,
        );
    }
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_arg_parse_rational_helper"
)]
pub unsafe extern "C-unwind" fn arg_parse_rational_helper(
    arg: *const arg,
    err_msg: *mut core::ffi::c_char,
) -> aom_rational {
    let mut rawval: i64 = 0;
    let mut endptr: *mut core::ffi::c_char = 0 as *mut core::ffi::c_char;
    let mut rat: aom_rational = {
        let init = aom_rational { num: 0, den: 1 };
        init
    };
    if !err_msg.is_null() {
        *err_msg.offset(0) = '\0' as i32 as core::ffi::c_char;
    }
    *crate::platform::ferrisma_errno() = 0;
    rawval = strtoll((*arg).val, &raw mut endptr, 10);
    let mut range_err = *crate::platform::ferrisma_errno() == libc::ERANGE;
    if *((*arg).val).offset(0) as i32 != '\0' as i32 && *endptr.offset(0) as i32 == '/' as i32 {
        if !range_err && rawval >= i32::MIN as i64 && rawval <= i32::MAX as i64 {
            rat.num = rawval as i32;
        } else {
            if !err_msg.is_null() {
                snprintf(
                    err_msg,
                    ARG_ERR_MSG_MAX_LEN as usize,
                    b"Option %s: Value %lld out of range for signed int\n\0" as *const u8
                        as *const core::ffi::c_char,
                    (*arg).name,
                    rawval,
                );
            }
            return rat;
        }
    } else {
        if !err_msg.is_null() {
            snprintf(
                err_msg,
                ARG_ERR_MSG_MAX_LEN as usize,
                b"Option %s: Expected / at '%c'\n\0" as *const u8 as *const core::ffi::c_char,
                (*arg).name,
                *endptr as i32,
            );
        }
        return rat;
    }
    *crate::platform::ferrisma_errno() = 0;
    rawval = strtoll(endptr.offset(1), &raw mut endptr, 10);
    range_err = *crate::platform::ferrisma_errno() == libc::ERANGE;
    if *((*arg).val).offset(0) as i32 != '\0' as i32 && *endptr.offset(0) as i32 == '\0' as i32 {
        if !range_err && rawval >= i32::MIN as i64 && rawval <= i32::MAX as i64 {
            rat.den = rawval as i32;
        } else {
            if !err_msg.is_null() {
                snprintf(
                    err_msg,
                    ARG_ERR_MSG_MAX_LEN as usize,
                    b"Option %s: Value %lld out of range for signed int\n\0" as *const u8
                        as *const core::ffi::c_char,
                    (*arg).name,
                    rawval,
                );
            }
            return rat;
        }
    } else {
        if !err_msg.is_null() {
            snprintf(
                err_msg,
                ARG_ERR_MSG_MAX_LEN as usize,
                b"Option %s: Invalid character '%c'\n\0" as *const u8 as *const core::ffi::c_char,
                (*arg).name,
                *endptr as i32,
            );
        }
        return rat;
    }
    return rat;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_arg_parse_enum_helper")]
pub unsafe extern "C-unwind" fn arg_parse_enum_helper(
    arg: *const arg,
    err_msg: *mut core::ffi::c_char,
) -> i32 {
    let mut listptr: *const arg_enum_list = 0 as *const arg_enum_list;
    let mut rawval: i64 = 0;
    let mut endptr: *mut core::ffi::c_char = 0 as *mut core::ffi::c_char;
    if !err_msg.is_null() {
        *err_msg.offset(0) = '\0' as i32 as core::ffi::c_char;
    }
    *crate::platform::ferrisma_errno() = 0;
    rawval = strtoll((*arg).val, &raw mut endptr, 10);
    if *crate::platform::ferrisma_errno() != libc::ERANGE
        && *((*arg).val).offset(0) as i32 != '\0' as i32
        && *endptr.offset(0) as i32 == '\0' as i32
    {
        listptr = (*(*arg).def).enums;
        while !((*listptr).name).is_null() {
            if (*listptr).val as i64 == rawval {
                return rawval as i32;
            }
            listptr = listptr.offset(1);
        }
    }
    listptr = (*(*arg).def).enums;
    while !((*listptr).name).is_null() {
        if strcmp((*arg).val, (*listptr).name) == 0 {
            return (*listptr).val;
        }
        listptr = listptr.offset(1);
    }
    if !err_msg.is_null() {
        snprintf(
            err_msg,
            ARG_ERR_MSG_MAX_LEN as usize,
            b"Option %s: Invalid value '%s'\n\0" as *const u8 as *const core::ffi::c_char,
            (*arg).name,
            (*arg).val,
        );
    }
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_arg_parse_enum_or_int_helper"
)]
pub unsafe extern "C-unwind" fn arg_parse_enum_or_int_helper(
    arg: *const arg,
    err_msg: *mut core::ffi::c_char,
) -> i32 {
    if !((*(*arg).def).enums).is_null() {
        return arg_parse_enum_helper(arg, err_msg);
    }
    return arg_parse_int_helper(arg, err_msg);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_arg_parse_list_helper")]
pub unsafe extern "C-unwind" fn arg_parse_list_helper(
    arg: *const arg,
    list: *mut i32,
    n: i32,
    err_msg: *mut core::ffi::c_char,
) -> i32 {
    let mut ptr: *const core::ffi::c_char = (*arg).val;
    let mut endptr: *mut core::ffi::c_char = 0 as *mut core::ffi::c_char;
    let mut i: i32 = 0;
    if !err_msg.is_null() {
        *err_msg.offset(0) = '\0' as i32 as core::ffi::c_char;
    }
    while *ptr.offset(0) as i32 != '\0' as i32 {
        *crate::platform::ferrisma_errno() = 0;
        let rawval: i64 = strtoll(ptr, &raw mut endptr, 10);
        if *crate::platform::ferrisma_errno() == libc::ERANGE
            || rawval < i32::MIN as i64
            || rawval > i32::MAX as i64
        {
            if !err_msg.is_null() {
                snprintf(
                    err_msg,
                    ARG_ERR_MSG_MAX_LEN as usize,
                    b"Option %s: Value %lld out of range for signed int\n\0" as *const u8
                        as *const core::ffi::c_char,
                    (*arg).name,
                    rawval,
                );
            }
            return 0;
        } else if i >= n {
            if !err_msg.is_null() {
                snprintf(
                    err_msg,
                    ARG_ERR_MSG_MAX_LEN as usize,
                    b"Option %s: List has more than %d entries\n\0" as *const u8
                        as *const core::ffi::c_char,
                    (*arg).name,
                    n,
                );
            }
            return 0;
        } else if *endptr as i32 == ',' as i32 {
            endptr = endptr.offset(1);
        } else if *endptr as i32 != '\0' as i32 {
            if !err_msg.is_null() {
                snprintf(
                    err_msg,
                    ARG_ERR_MSG_MAX_LEN as usize,
                    b"Option %s: Bad list separator '%c'\n\0" as *const u8
                        as *const core::ffi::c_char,
                    (*arg).name,
                    *endptr as i32,
                );
            }
            return 0;
        }
        let fresh0 = i;
        i = i + 1;
        *list.offset(fresh0 as isize) = rawval as i32;
        ptr = endptr;
    }
    return i;
}
