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
// Safe Rust option matching and typed argument parsing for libaom codec options.

#![forbid(unsafe_code)]

use crate::types::{aom_rational, arg, arg_def, ARG_ERR_MSG_MAX_LEN};

fn clear_err_msg(err_msg: &mut Option<&mut [u8]>) {
    if let Some(buf) = err_msg.as_deref_mut() {
        if let Some(first) = buf.first_mut() {
            *first = 0;
        }
    }
}

fn write_err_parts(err_msg: Option<&mut [u8]>, parts: &[&[u8]]) {
    let Some(buf) = err_msg else {
        return;
    };
    let cap = buf.len().min(ARG_ERR_MSG_MAX_LEN as usize);
    if cap == 0 {
        return;
    }
    let max_bytes = cap - 1;
    let mut written = 0usize;
    for part in parts {
        if written >= max_bytes {
            break;
        }
        let take = part.len().min(max_bytes - written);
        buf[written..written + take].copy_from_slice(&part[..take]);
        written += take;
    }
    buf[written] = 0;
}

fn is_c_space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

/// Parses a base-10 unsigned 64-bit integer with C `strtoull(..., 10)` semantics.
///
/// Returns `(value, end_offset, range_err)`. If no digits are present, returns `(0, 0, false)`.
fn parse_c_base10_u64(s: &[u8]) -> (u64, usize, bool) {
    let mut pos = 0usize;
    while pos < s.len() && is_c_space(s[pos]) {
        pos += 1;
    }
    let mut negative = false;
    if pos < s.len() {
        match s[pos] {
            b'+' => pos += 1,
            b'-' => {
                negative = true;
                pos += 1;
            }
            _ => {}
        }
    }
    if pos >= s.len() || !s[pos].is_ascii_digit() {
        return (0, 0, false);
    }
    let mut acc: u64 = 0;
    let mut overflow = false;
    while pos < s.len() && s[pos].is_ascii_digit() {
        let digit = (s[pos] - b'0') as u64;
        if !overflow {
            match acc.checked_mul(10).and_then(|v| v.checked_add(digit)) {
                Some(next) => acc = next,
                None => overflow = true,
            }
        }
        pos += 1;
    }
    if overflow {
        (u64::MAX, pos, true)
    } else if negative {
        (acc.wrapping_neg(), pos, false)
    } else {
        (acc, pos, false)
    }
}

/// Parses a base-10 signed 64-bit integer with C `strtoll(..., 10)` semantics.
///
/// Returns `(value, end_offset, range_err)`. If no digits are present, returns `(0, 0, false)`.
fn parse_c_base10_i64(s: &[u8]) -> (i64, usize, bool) {
    let mut pos = 0usize;
    while pos < s.len() && is_c_space(s[pos]) {
        pos += 1;
    }
    let mut negative = false;
    if pos < s.len() {
        match s[pos] {
            b'+' => pos += 1,
            b'-' => {
                negative = true;
                pos += 1;
            }
            _ => {}
        }
    }
    if pos >= s.len() || !s[pos].is_ascii_digit() {
        return (0, 0, false);
    }
    let limit: u64 = if negative {
        (i64::MAX as u64) + 1
    } else {
        i64::MAX as u64
    };
    let mut acc: u64 = 0;
    let mut overflow = false;
    while pos < s.len() && s[pos].is_ascii_digit() {
        let digit = (s[pos] - b'0') as u64;
        if !overflow {
            match acc.checked_mul(10).and_then(|v| v.checked_add(digit)) {
                Some(next) if next <= limit => acc = next,
                _ => overflow = true,
            }
        }
        pos += 1;
    }
    if overflow {
        (if negative { i64::MIN } else { i64::MAX }, pos, true)
    } else if negative {
        if acc == (i64::MAX as u64) + 1 {
            (i64::MIN, pos, false)
        } else {
            (-(acc as i64), pos, false)
        }
    } else {
        (acc as i64, pos, false)
    }
}

pub fn arg_match<'a>(
    def: &'a arg_def,
    argv0: &'a [u8],
    argv1: Option<&'a [u8]>,
    mut err_msg: Option<&mut [u8]>,
) -> Option<arg<'a>> {
    clear_err_msg(&mut err_msg);
    assert!(def.has_val == 0 || def.has_val == 1 || def.has_val == -1);
    if argv0.first() != Some(&b'-') {
        return None;
    }

    let mut matched_name: Option<&'a [u8]> = None;
    let mut matched_val: Option<&'a [u8]> = None;

    if def
        .short_name
        .is_some_and(|short_name| &argv0[1..] == short_name.as_bytes())
    {
        matched_name = Some(&argv0[1..]);
        matched_val = if def.has_val != 0 { argv1 } else { None };
    } else if let Some(long_name) = def.long_name {
        let long_bytes = long_name.as_bytes();
        if argv0.get(1) == Some(&b'-') {
            let rest = &argv0[2..];
            if rest.starts_with(long_bytes) {
                match rest.get(long_bytes.len()) {
                    Some(&b'=') => {
                        matched_name = Some(rest);
                        matched_val = Some(&rest[long_bytes.len() + 1..]);
                    }
                    None => {
                        matched_name = Some(rest);
                        matched_val = None;
                    }
                    _ => {}
                }
            }
        }
    }

    let name = matched_name?;
    if def.has_val == -1 {
        return Some(arg {
            name,
            val: matched_val,
            def,
        });
    }
    if matched_val.is_none() && def.has_val != 0 {
        write_err_parts(
            err_msg,
            &[b"Error: option ", name, b" requires argument.\n"],
        );
        return None;
    }
    if matched_val.is_some() && def.has_val == 0 {
        write_err_parts(
            err_msg,
            &[b"Error: option ", name, b" requires no argument.\n"],
        );
        return None;
    }
    Some(arg {
        name,
        val: matched_val,
        def,
    })
}

pub fn arg_parse_uint(arg: &arg<'_>, mut err_msg: Option<&mut [u8]>) -> u32 {
    clear_err_msg(&mut err_msg);
    let val = arg.val.unwrap_or(b"");
    let (rawval, end, range_err) = parse_c_base10_u64(val);
    if !val.is_empty() && end == val.len() {
        if !range_err && rawval <= u32::MAX as u64 {
            return rawval as u32;
        }
        let num = rawval.to_string();
        write_err_parts(
            err_msg,
            &[
                b"Option ",
                arg.name,
                b": Value ",
                num.as_bytes(),
                b" out of range for unsigned int\n",
            ],
        );
        return 0;
    }
    let bad = [val.get(end).copied().unwrap_or(0)];
    write_err_parts(
        err_msg,
        &[b"Option ", arg.name, b": Invalid character '", &bad, b"'\n"],
    );
    0
}

pub fn arg_parse_int(arg: &arg<'_>, mut err_msg: Option<&mut [u8]>) -> i32 {
    clear_err_msg(&mut err_msg);
    let val = arg.val.unwrap_or(b"");
    let (rawval, end, range_err) = parse_c_base10_i64(val);
    if !val.is_empty() && end == val.len() {
        if !range_err && (i32::MIN as i64..=i32::MAX as i64).contains(&rawval) {
            return rawval as i32;
        }
        let num = rawval.to_string();
        write_err_parts(
            err_msg,
            &[
                b"Option ",
                arg.name,
                b": Value ",
                num.as_bytes(),
                b" out of range for signed int\n",
            ],
        );
        return 0;
    }
    let bad = [val.get(end).copied().unwrap_or(0)];
    write_err_parts(
        err_msg,
        &[b"Option ", arg.name, b": Invalid character '", &bad, b"'\n"],
    );
    0
}

pub fn arg_parse_rational(arg: &arg<'_>, mut err_msg: Option<&mut [u8]>) -> aom_rational {
    let mut rat = aom_rational { num: 0, den: 1 };
    clear_err_msg(&mut err_msg);
    let val = arg.val.unwrap_or(b"");
    let (rawval, end, range_err) = parse_c_base10_i64(val);
    if !val.is_empty() && val.get(end) == Some(&b'/') {
        if !range_err && (i32::MIN as i64..=i32::MAX as i64).contains(&rawval) {
            rat.num = rawval as i32;
        } else {
            let num = rawval.to_string();
            write_err_parts(
                err_msg,
                &[
                    b"Option ",
                    arg.name,
                    b": Value ",
                    num.as_bytes(),
                    b" out of range for signed int\n",
                ],
            );
            return rat;
        }
    } else {
        let bad = [val.get(end).copied().unwrap_or(0)];
        write_err_parts(
            err_msg,
            &[b"Option ", arg.name, b": Expected / at '", &bad, b"'\n"],
        );
        return rat;
    }

    let den_slice = &val[end + 1..];
    let (rawval, den_end, range_err) = parse_c_base10_i64(den_slice);
    if !val.is_empty() && den_end == den_slice.len() {
        if !range_err && (i32::MIN as i64..=i32::MAX as i64).contains(&rawval) {
            rat.den = rawval as i32;
        } else {
            let num = rawval.to_string();
            write_err_parts(
                err_msg,
                &[
                    b"Option ",
                    arg.name,
                    b": Value ",
                    num.as_bytes(),
                    b" out of range for signed int\n",
                ],
            );
            return rat;
        }
    } else {
        let bad = [den_slice.get(den_end).copied().unwrap_or(0)];
        write_err_parts(
            err_msg,
            &[b"Option ", arg.name, b": Invalid character '", &bad, b"'\n"],
        );
        return rat;
    }
    rat
}

pub fn arg_parse_enum(arg: &arg<'_>, mut err_msg: Option<&mut [u8]>) -> i32 {
    clear_err_msg(&mut err_msg);
    let val = arg.val.unwrap_or(b"");
    let (rawval, end, range_err) = parse_c_base10_i64(val);
    if !range_err && !val.is_empty() && end == val.len() {
        for entry in arg.def.enums {
            if entry.val as i64 == rawval {
                return rawval as i32;
            }
        }
    }
    for entry in arg.def.enums {
        if entry.name.as_bytes() == val {
            return entry.val;
        }
    }
    write_err_parts(
        err_msg,
        &[b"Option ", arg.name, b": Invalid value '", val, b"'\n"],
    );
    0
}

pub fn arg_parse_enum_or_int(arg: &arg<'_>, err_msg: Option<&mut [u8]>) -> i32 {
    if !arg.def.enums.is_empty() {
        arg_parse_enum(arg, err_msg)
    } else {
        arg_parse_int(arg, err_msg)
    }
}

pub fn arg_parse_list(arg: &arg<'_>, list: &mut [i32], mut err_msg: Option<&mut [u8]>) -> i32 {
    clear_err_msg(&mut err_msg);
    let mut rest = arg.val.unwrap_or(b"");
    let mut i = 0usize;
    while !rest.is_empty() {
        let (rawval, end, range_err) = parse_c_base10_i64(rest);
        if range_err || rawval < i32::MIN as i64 || rawval > i32::MAX as i64 {
            let num = rawval.to_string();
            write_err_parts(
                err_msg,
                &[
                    b"Option ",
                    arg.name,
                    b": Value ",
                    num.as_bytes(),
                    b" out of range for signed int\n",
                ],
            );
            return 0;
        } else if i >= list.len() {
            let max_entries = list.len().to_string();
            write_err_parts(
                err_msg,
                &[
                    b"Option ",
                    arg.name,
                    b": List has more than ",
                    max_entries.as_bytes(),
                    b" entries\n",
                ],
            );
            return 0;
        } else if rest.get(end) == Some(&b',') {
            rest = &rest[end + 1..];
        } else if end < rest.len() {
            let bad = [rest[end]];
            write_err_parts(
                err_msg,
                &[
                    b"Option ",
                    arg.name,
                    b": Bad list separator '",
                    &bad,
                    b"'\n",
                ],
            );
            return 0;
        } else {
            rest = b"";
        }
        list[i] = rawval as i32;
        i += 1;
    }
    i as i32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::arg_enum_list;

    const EMPTY_DEF: arg_def = arg_def {
        short_name: Some("x"),
        long_name: Some("opt"),
        has_val: 1,
        desc: "",
        enums: &[],
    };

    #[test]
    fn arg_match_handles_long_short_and_val_requirements() {
        let mut err = [0u8; 256];
        let matched = arg_match(&EMPTY_DEF, b"--opt=42", None, Some(&mut err)).unwrap();
        assert_eq!(matched.name, b"opt=42");
        assert_eq!(matched.val, Some(b"42".as_slice()));
        assert_eq!(err[0], 0);

        // Missing value when has_val == 1 reports error.
        assert!(arg_match(&EMPTY_DEF, b"--opt", None, Some(&mut err)).is_none());
        assert_ne!(err[0], 0);

        // Short name with separate argv1.
        let matched = arg_match(&EMPTY_DEF, b"-x", Some(b"7"), Some(&mut err)).unwrap();
        assert_eq!(matched.name, b"x");
        assert_eq!(matched.val, Some(b"7".as_slice()));
        assert_eq!(err[0], 0);

        // Optional value (has_val == -1) allows both bare and =val.
        let opt_def = arg_def {
            has_val: -1,
            ..EMPTY_DEF
        };
        let bare = arg_match(&opt_def, b"--opt", None, Some(&mut err)).unwrap();
        assert_eq!(bare.val, None);
        let with_val = arg_match(&opt_def, b"--opt=5", None, Some(&mut err)).unwrap();
        assert_eq!(with_val.val, Some(b"5".as_slice()));

        // No-value flag (has_val == 0) rejects =val.
        let flag_def = arg_def {
            has_val: 0,
            ..EMPTY_DEF
        };
        assert!(arg_match(&flag_def, b"--opt=1", None, Some(&mut err)).is_none());
        assert_ne!(err[0], 0);
        assert!(arg_match(&flag_def, b"--opt", None, Some(&mut err)).is_some());
        assert_eq!(err[0], 0);
    }

    #[test]
    fn arg_parse_handles_whitespace_signs_and_errors() {
        let mut err = [0u8; 256];
        let mk = |val: &'static [u8]| arg {
            name: b"opt",
            val: Some(val),
            def: &EMPTY_DEF,
        };

        assert_eq!(arg_parse_uint(&mk(b"  +123"), Some(&mut err)), 123);
        assert_eq!(err[0], 0);
        assert_eq!(arg_parse_uint(&mk(b"-0"), Some(&mut err)), 0);
        assert_eq!(err[0], 0);
        assert_eq!(arg_parse_uint(&mk(b""), Some(&mut err)), 0);
        assert_ne!(err[0], 0);

        assert_eq!(arg_parse_int(&mk(b" -42"), Some(&mut err)), -42);
        assert_eq!(err[0], 0);
        assert_eq!(arg_parse_int(&mk(b"12x"), Some(&mut err)), 0);
        assert_ne!(err[0], 0);

        let r = arg_parse_rational(&mk(b"30/1"), Some(&mut err));
        assert_eq!((r.num, r.den), (30, 1));
        assert_eq!(err[0], 0);

        let mut list = [0i32; 2];
        assert_eq!(arg_parse_list(&mk(b"1,2,3"), &mut list, Some(&mut err)), 0);
        assert_ne!(err[0], 0);
        assert_eq!(arg_parse_list(&mk(b"1;2"), &mut list, Some(&mut err)), 0);
        assert_ne!(err[0], 0);

        const ENUMS: &[arg_enum_list] = &[
            arg_enum_list {
                name: "psnr",
                val: 0,
            },
            arg_enum_list {
                name: "ssim",
                val: 1,
            },
        ];
        let enum_def = arg_def {
            enums: ENUMS,
            ..EMPTY_DEF
        };
        let ea = arg {
            name: b"tune",
            val: Some(b"ssim"),
            def: &enum_def,
        };
        assert_eq!(arg_parse_enum_or_int(&ea, Some(&mut err)), 1);
        assert_eq!(err[0], 0);
    }
}
