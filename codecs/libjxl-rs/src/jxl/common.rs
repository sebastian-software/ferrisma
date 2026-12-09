// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! `SpeedTier`, codestream/container signature bytes, and `MAX_NUM_PASSES`
//! from `lib/jxl/common.h`. Upstream C++ build-flag macros and unused shared
//! helper templates from `common.h` are omitted unless reached by ported units.

pub const MAX_NUM_PASSES: usize = 11;
pub const JXL_SIGNATURE_BOX: [u8; 12] = [
    0, 0, 0, 0x0c, b'J', b'X', b'L', b' ', 0x0d, 0x0a, 0x87, 0x0a,
];

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
#[repr(i32)]
pub enum SpeedTier {
    TectonicPlate = -1,
    Glacier = 0,
    Tortoise = 1,
    Kitten = 2,
    Squirrel = 3,
    Wombat = 4,
    Hare = 5,
    Cheetah = 6,
    Falcon = 7,
    Thunder = 8,
    Lightning = 9,
}
