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

// Ported from upstream/aom/aom_ports/mem_ops.h: the functions and tables that more than one module uses.

pub(crate) unsafe extern "C-unwind" fn mem_get_le32_as_int(vmem: *const core::ffi::c_void) -> u32 {
    let mut val: u32 = 0;
    let mem: *const u8 = vmem as *const u8;
    val = (*mem.offset(3) as u32) << 24;
    val |= ((*mem.offset(2) as i32) << 16) as u32;
    val |= ((*mem.offset(1) as i32) << 8) as u32;
    val |= *mem.offset(0) as u32;
    return val;
}
