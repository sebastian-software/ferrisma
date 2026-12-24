// Copyright (c) 2006, 2008 Edward Rosten
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions
// are met:
//
//  *Redistributions of source code must retain the above copyright
//   notice, this list of conditions and the following disclaimer.
//
//  *Redistributions in binary form must reproduce the above copyright
//   notice, this list of conditions and the following disclaimer in the
//   documentation and/or other materials provided with the distribution.
//
//  *Neither the name of the University of Cambridge nor the names of
//   its contributors may be used to endorse or promote products derived
//   from this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
// "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
// LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
// A PARTICULAR PURPOSE ARE DISCLAIMED.  IN NO EVENT SHALL THE COPYRIGHT OWNER
// OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL,
// EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO,
// PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR
// PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF
// LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING
// NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

// clang-format off
/*This is mechanically generated code*/

// Ported from upstream/aom/third_party/fastfeat/fast_9.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;
use libc::{free, malloc, realloc};

unsafe extern "C-unwind" fn fast9_corner_score(
    p: *const byte,
    pixel: *const i32,
    bstart: i32,
) -> i32 {
    let mut current_block: u64;
    let mut bmin: i32 = bstart;
    let mut bmax: i32 = 255;
    let mut b: i32 = (bmax + bmin) / 2;
    loop {
        let cb: i32 = *p as i32 + b;
        let c_b: i32 = *p as i32 - b;
        if *p.offset(*pixel.offset(0) as isize) as i32 > cb {
            if *p.offset(*pixel.offset(1) as isize) as i32 > cb {
                if *p.offset(*pixel.offset(2) as isize) as i32 > cb {
                    if *p.offset(*pixel.offset(3) as isize) as i32 > cb {
                        if *p.offset(*pixel.offset(4) as isize) as i32 > cb {
                            if *p.offset(*pixel.offset(5) as isize) as i32 > cb {
                                if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(7) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(8) as isize) as i32 > cb {
                                            current_block = 0;
                                        } else if *p.offset(*pixel.offset(15) as isize) as i32 > cb
                                        {
                                            current_block = 0;
                                        } else {
                                            current_block = 1;
                                        }
                                    } else if (*p.offset(*pixel.offset(7) as isize) as i32) < c_b {
                                        if *p.offset(*pixel.offset(14) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(15) as isize) as i32 > cb {
                                                current_block = 0;
                                            } else {
                                                current_block = 1;
                                            }
                                        } else if (*p.offset(*pixel.offset(14) as isize) as i32)
                                            < c_b
                                        {
                                            if (*p.offset(*pixel.offset(8) as isize) as i32) < c_b {
                                                if (*p.offset(*pixel.offset(9) as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(10) as isize)
                                                        as i32)
                                                        < c_b
                                                    {
                                                        if (*p.offset(*pixel.offset(11) as isize)
                                                            as i32)
                                                            < c_b
                                                        {
                                                            if (*p
                                                                .offset(*pixel.offset(12) as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                if (*p.offset(
                                                                    *pixel.offset(13) as isize
                                                                )
                                                                    as i32)
                                                                    < c_b
                                                                {
                                                                    if (*p
                                                                        .offset(*pixel.offset(15)
                                                                            as isize)
                                                                        as i32)
                                                                        < c_b
                                                                    {
                                                                        current_block = 0;
                                                                    } else {
                                                                        current_block = 1;
                                                                    }
                                                                } else {
                                                                    current_block = 1;
                                                                }
                                                            } else {
                                                                current_block = 1;
                                                            }
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else if *p.offset(*pixel.offset(14) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(15) as isize) as i32 > cb {
                                            current_block = 0;
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else if (*p.offset(*pixel.offset(6) as isize) as i32) < c_b {
                                    if *p.offset(*pixel.offset(15) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(13) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(14) as isize) as i32 > cb {
                                                current_block = 0;
                                            } else {
                                                current_block = 1;
                                            }
                                        } else if (*p.offset(*pixel.offset(13) as isize) as i32)
                                            < c_b
                                        {
                                            if (*p.offset(*pixel.offset(7) as isize) as i32) < c_b {
                                                if (*p.offset(*pixel.offset(8) as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(9) as isize) as i32)
                                                        < c_b
                                                    {
                                                        if (*p.offset(*pixel.offset(10) as isize)
                                                            as i32)
                                                            < c_b
                                                        {
                                                            if (*p
                                                                .offset(*pixel.offset(11) as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                if (*p.offset(
                                                                    *pixel.offset(12) as isize
                                                                )
                                                                    as i32)
                                                                    < c_b
                                                                {
                                                                    if (*p
                                                                        .offset(*pixel.offset(14)
                                                                            as isize)
                                                                        as i32)
                                                                        < c_b
                                                                    {
                                                                        current_block = 0;
                                                                    } else {
                                                                        current_block = 1;
                                                                    }
                                                                } else {
                                                                    current_block = 1;
                                                                }
                                                            } else {
                                                                current_block = 1;
                                                            }
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else if (*p.offset(*pixel.offset(7) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(8) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(9) as isize) as i32) < c_b {
                                                if (*p.offset(*pixel.offset(10) as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(11) as isize)
                                                        as i32)
                                                        < c_b
                                                    {
                                                        if (*p.offset(*pixel.offset(12) as isize)
                                                            as i32)
                                                            < c_b
                                                        {
                                                            if (*p
                                                                .offset(*pixel.offset(13) as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                if (*p.offset(
                                                                    *pixel.offset(14) as isize
                                                                )
                                                                    as i32)
                                                                    < c_b
                                                                {
                                                                    current_block = 0;
                                                                } else {
                                                                    current_block = 1;
                                                                }
                                                            } else {
                                                                current_block = 1;
                                                            }
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else if *p.offset(*pixel.offset(13) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(14) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(15) as isize) as i32 > cb {
                                            current_block = 0;
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else if (*p.offset(*pixel.offset(13) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(7) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(8) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(9) as isize) as i32) < c_b {
                                                if (*p.offset(*pixel.offset(10) as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(11) as isize)
                                                        as i32)
                                                        < c_b
                                                    {
                                                        if (*p.offset(*pixel.offset(12) as isize)
                                                            as i32)
                                                            < c_b
                                                        {
                                                            if (*p
                                                                .offset(*pixel.offset(14) as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                if (*p.offset(
                                                                    *pixel.offset(15) as isize
                                                                )
                                                                    as i32)
                                                                    < c_b
                                                                {
                                                                    current_block = 0;
                                                                } else {
                                                                    current_block = 1;
                                                                }
                                                            } else {
                                                                current_block = 1;
                                                            }
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else if (*p.offset(*pixel.offset(5) as isize) as i32) < c_b {
                                if *p.offset(*pixel.offset(14) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(12) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(13) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(15) as isize) as i32 > cb {
                                                current_block = 0;
                                            } else if *p.offset(*pixel.offset(6) as isize) as i32
                                                > cb
                                            {
                                                if *p.offset(*pixel.offset(7) as isize) as i32 > cb
                                                {
                                                    if *p.offset(*pixel.offset(8) as isize) as i32
                                                        > cb
                                                    {
                                                        if *p.offset(*pixel.offset(9) as isize)
                                                            as i32
                                                            > cb
                                                        {
                                                            if *p.offset(*pixel.offset(10) as isize)
                                                                as i32
                                                                > cb
                                                            {
                                                                if *p.offset(
                                                                    *pixel.offset(11) as isize
                                                                )
                                                                    as i32
                                                                    > cb
                                                                {
                                                                    current_block = 0;
                                                                } else {
                                                                    current_block = 1;
                                                                }
                                                            } else {
                                                                current_block = 1;
                                                            }
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else if (*p.offset(*pixel.offset(12) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(6) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(7) as isize) as i32) < c_b {
                                                if (*p.offset(*pixel.offset(8) as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(9) as isize) as i32)
                                                        < c_b
                                                    {
                                                        if (*p.offset(*pixel.offset(10) as isize)
                                                            as i32)
                                                            < c_b
                                                        {
                                                            if (*p
                                                                .offset(*pixel.offset(11) as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                if (*p.offset(
                                                                    *pixel.offset(13) as isize
                                                                )
                                                                    as i32)
                                                                    < c_b
                                                                {
                                                                    current_block = 0;
                                                                } else {
                                                                    current_block = 1;
                                                                }
                                                            } else {
                                                                current_block = 1;
                                                            }
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else if (*p.offset(*pixel.offset(14) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(7) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(8) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(9) as isize) as i32) < c_b {
                                                if (*p.offset(*pixel.offset(10) as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(11) as isize)
                                                        as i32)
                                                        < c_b
                                                    {
                                                        if (*p.offset(*pixel.offset(12) as isize)
                                                            as i32)
                                                            < c_b
                                                        {
                                                            if (*p
                                                                .offset(*pixel.offset(13) as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                if (*p.offset(
                                                                    *pixel.offset(6) as isize
                                                                )
                                                                    as i32)
                                                                    < c_b
                                                                {
                                                                    current_block = 0;
                                                                } else if (*p.offset(
                                                                    *pixel.offset(15) as isize,
                                                                )
                                                                    as i32)
                                                                    < c_b
                                                                {
                                                                    current_block = 0;
                                                                } else {
                                                                    current_block = 1;
                                                                }
                                                            } else {
                                                                current_block = 1;
                                                            }
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else if (*p.offset(*pixel.offset(6) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(7) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(8) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(9) as isize) as i32) < c_b {
                                                if (*p.offset(*pixel.offset(10) as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(11) as isize)
                                                        as i32)
                                                        < c_b
                                                    {
                                                        if (*p.offset(*pixel.offset(12) as isize)
                                                            as i32)
                                                            < c_b
                                                        {
                                                            if (*p
                                                                .offset(*pixel.offset(13) as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                current_block = 0;
                                                            } else {
                                                                current_block = 1;
                                                            }
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else if *p.offset(*pixel.offset(12) as isize) as i32 > cb {
                                if *p.offset(*pixel.offset(13) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(14) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(15) as isize) as i32 > cb {
                                            current_block = 0;
                                        } else if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(7) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(8) as isize) as i32 > cb
                                                {
                                                    if *p.offset(*pixel.offset(9) as isize) as i32
                                                        > cb
                                                    {
                                                        if *p.offset(*pixel.offset(10) as isize)
                                                            as i32
                                                            > cb
                                                        {
                                                            if *p.offset(*pixel.offset(11) as isize)
                                                                as i32
                                                                > cb
                                                            {
                                                                current_block = 0;
                                                            } else {
                                                                current_block = 1;
                                                            }
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else if (*p.offset(*pixel.offset(12) as isize) as i32) < c_b {
                                if (*p.offset(*pixel.offset(7) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(8) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(9) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(10) as isize) as i32) < c_b
                                            {
                                                if (*p.offset(*pixel.offset(11) as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(13) as isize)
                                                        as i32)
                                                        < c_b
                                                    {
                                                        if (*p.offset(*pixel.offset(14) as isize)
                                                            as i32)
                                                            < c_b
                                                        {
                                                            if (*p.offset(*pixel.offset(6) as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                current_block = 0;
                                                            } else if (*p
                                                                .offset(*pixel.offset(15) as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                current_block = 0;
                                                            } else {
                                                                current_block = 1;
                                                            }
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else if (*p.offset(*pixel.offset(4) as isize) as i32) < c_b {
                            if *p.offset(*pixel.offset(13) as isize) as i32 > cb {
                                if *p.offset(*pixel.offset(11) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(12) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(14) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(15) as isize) as i32 > cb {
                                                current_block = 0;
                                            } else if *p.offset(*pixel.offset(6) as isize) as i32
                                                > cb
                                            {
                                                if *p.offset(*pixel.offset(7) as isize) as i32 > cb
                                                {
                                                    if *p.offset(*pixel.offset(8) as isize) as i32
                                                        > cb
                                                    {
                                                        if *p.offset(*pixel.offset(9) as isize)
                                                            as i32
                                                            > cb
                                                        {
                                                            if *p.offset(*pixel.offset(10) as isize)
                                                                as i32
                                                                > cb
                                                            {
                                                                current_block = 0;
                                                            } else {
                                                                current_block = 1;
                                                            }
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else if *p.offset(*pixel.offset(5) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(7) as isize) as i32 > cb
                                                {
                                                    if *p.offset(*pixel.offset(8) as isize) as i32
                                                        > cb
                                                    {
                                                        if *p.offset(*pixel.offset(9) as isize)
                                                            as i32
                                                            > cb
                                                        {
                                                            if *p.offset(*pixel.offset(10) as isize)
                                                                as i32
                                                                > cb
                                                            {
                                                                current_block = 0;
                                                            } else {
                                                                current_block = 1;
                                                            }
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else if (*p.offset(*pixel.offset(11) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(5) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(6) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(7) as isize) as i32) < c_b {
                                                if (*p.offset(*pixel.offset(8) as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(9) as isize) as i32)
                                                        < c_b
                                                    {
                                                        if (*p.offset(*pixel.offset(10) as isize)
                                                            as i32)
                                                            < c_b
                                                        {
                                                            if (*p
                                                                .offset(*pixel.offset(12) as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                current_block = 0;
                                                            } else {
                                                                current_block = 1;
                                                            }
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else if (*p.offset(*pixel.offset(13) as isize) as i32) < c_b {
                                if (*p.offset(*pixel.offset(7) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(8) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(9) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(10) as isize) as i32) < c_b
                                            {
                                                if (*p.offset(*pixel.offset(11) as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(12) as isize)
                                                        as i32)
                                                        < c_b
                                                    {
                                                        if (*p.offset(*pixel.offset(6) as isize)
                                                            as i32)
                                                            < c_b
                                                        {
                                                            if (*p.offset(*pixel.offset(5) as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                current_block = 0;
                                                            } else if (*p
                                                                .offset(*pixel.offset(14) as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                current_block = 0;
                                                            } else {
                                                                current_block = 1;
                                                            }
                                                        } else if (*p
                                                            .offset(*pixel.offset(14) as isize)
                                                            as i32)
                                                            < c_b
                                                        {
                                                            if (*p
                                                                .offset(*pixel.offset(15) as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                current_block = 0;
                                                            } else {
                                                                current_block = 1;
                                                            }
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else if (*p.offset(*pixel.offset(5) as isize) as i32) < c_b {
                                if (*p.offset(*pixel.offset(6) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(7) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(8) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(9) as isize) as i32) < c_b {
                                                if (*p.offset(*pixel.offset(10) as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(11) as isize)
                                                        as i32)
                                                        < c_b
                                                    {
                                                        if (*p.offset(*pixel.offset(12) as isize)
                                                            as i32)
                                                            < c_b
                                                        {
                                                            current_block = 0;
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else if *p.offset(*pixel.offset(11) as isize) as i32 > cb {
                            if *p.offset(*pixel.offset(12) as isize) as i32 > cb {
                                if *p.offset(*pixel.offset(13) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(14) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(15) as isize) as i32 > cb {
                                            current_block = 0;
                                        } else if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(7) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(8) as isize) as i32 > cb
                                                {
                                                    if *p.offset(*pixel.offset(9) as isize) as i32
                                                        > cb
                                                    {
                                                        if *p.offset(*pixel.offset(10) as isize)
                                                            as i32
                                                            > cb
                                                        {
                                                            current_block = 0;
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else if *p.offset(*pixel.offset(5) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(7) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(8) as isize) as i32 > cb
                                                {
                                                    if *p.offset(*pixel.offset(9) as isize) as i32
                                                        > cb
                                                    {
                                                        if *p.offset(*pixel.offset(10) as isize)
                                                            as i32
                                                            > cb
                                                        {
                                                            current_block = 0;
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else if (*p.offset(*pixel.offset(11) as isize) as i32) < c_b {
                            if (*p.offset(*pixel.offset(7) as isize) as i32) < c_b {
                                if (*p.offset(*pixel.offset(8) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(9) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(10) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(12) as isize) as i32) < c_b
                                            {
                                                if (*p.offset(*pixel.offset(13) as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(6) as isize) as i32)
                                                        < c_b
                                                    {
                                                        if (*p.offset(*pixel.offset(5) as isize)
                                                            as i32)
                                                            < c_b
                                                        {
                                                            current_block = 0;
                                                        } else if (*p
                                                            .offset(*pixel.offset(14) as isize)
                                                            as i32)
                                                            < c_b
                                                        {
                                                            current_block = 0;
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else if (*p.offset(*pixel.offset(14) as isize)
                                                        as i32)
                                                        < c_b
                                                    {
                                                        if (*p.offset(*pixel.offset(15) as isize)
                                                            as i32)
                                                            < c_b
                                                        {
                                                            current_block = 0;
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else {
                            current_block = 1;
                        }
                    } else if (*p.offset(*pixel.offset(3) as isize) as i32) < c_b {
                        if *p.offset(*pixel.offset(10) as isize) as i32 > cb {
                            if *p.offset(*pixel.offset(11) as isize) as i32 > cb {
                                if *p.offset(*pixel.offset(12) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(13) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(14) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(15) as isize) as i32 > cb {
                                                current_block = 0;
                                            } else if *p.offset(*pixel.offset(6) as isize) as i32
                                                > cb
                                            {
                                                if *p.offset(*pixel.offset(7) as isize) as i32 > cb
                                                {
                                                    if *p.offset(*pixel.offset(8) as isize) as i32
                                                        > cb
                                                    {
                                                        if *p.offset(*pixel.offset(9) as isize)
                                                            as i32
                                                            > cb
                                                        {
                                                            current_block = 0;
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else if *p.offset(*pixel.offset(5) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(7) as isize) as i32 > cb
                                                {
                                                    if *p.offset(*pixel.offset(8) as isize) as i32
                                                        > cb
                                                    {
                                                        if *p.offset(*pixel.offset(9) as isize)
                                                            as i32
                                                            > cb
                                                        {
                                                            current_block = 0;
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else if *p.offset(*pixel.offset(4) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(5) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(7) as isize) as i32 > cb
                                                {
                                                    if *p.offset(*pixel.offset(8) as isize) as i32
                                                        > cb
                                                    {
                                                        if *p.offset(*pixel.offset(9) as isize)
                                                            as i32
                                                            > cb
                                                        {
                                                            current_block = 0;
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else if (*p.offset(*pixel.offset(10) as isize) as i32) < c_b {
                            if (*p.offset(*pixel.offset(7) as isize) as i32) < c_b {
                                if (*p.offset(*pixel.offset(8) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(9) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(11) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(6) as isize) as i32) < c_b {
                                                if (*p.offset(*pixel.offset(5) as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(4) as isize) as i32)
                                                        < c_b
                                                    {
                                                        current_block = 0;
                                                    } else if (*p.offset(*pixel.offset(12) as isize)
                                                        as i32)
                                                        < c_b
                                                    {
                                                        if (*p.offset(*pixel.offset(13) as isize)
                                                            as i32)
                                                            < c_b
                                                        {
                                                            current_block = 0;
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else if (*p.offset(*pixel.offset(12) as isize)
                                                    as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(13) as isize)
                                                        as i32)
                                                        < c_b
                                                    {
                                                        if (*p.offset(*pixel.offset(14) as isize)
                                                            as i32)
                                                            < c_b
                                                        {
                                                            current_block = 0;
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else if (*p.offset(*pixel.offset(12) as isize) as i32)
                                                < c_b
                                            {
                                                if (*p.offset(*pixel.offset(13) as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(14) as isize)
                                                        as i32)
                                                        < c_b
                                                    {
                                                        if (*p.offset(*pixel.offset(15) as isize)
                                                            as i32)
                                                            < c_b
                                                        {
                                                            current_block = 0;
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else {
                            current_block = 1;
                        }
                    } else if *p.offset(*pixel.offset(10) as isize) as i32 > cb {
                        if *p.offset(*pixel.offset(11) as isize) as i32 > cb {
                            if *p.offset(*pixel.offset(12) as isize) as i32 > cb {
                                if *p.offset(*pixel.offset(13) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(14) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(15) as isize) as i32 > cb {
                                            current_block = 0;
                                        } else if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(7) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(8) as isize) as i32 > cb
                                                {
                                                    if *p.offset(*pixel.offset(9) as isize) as i32
                                                        > cb
                                                    {
                                                        current_block = 0;
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else if *p.offset(*pixel.offset(5) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(7) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(8) as isize) as i32 > cb
                                                {
                                                    if *p.offset(*pixel.offset(9) as isize) as i32
                                                        > cb
                                                    {
                                                        current_block = 0;
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else if *p.offset(*pixel.offset(4) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(5) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(7) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(8) as isize) as i32 > cb
                                                {
                                                    if *p.offset(*pixel.offset(9) as isize) as i32
                                                        > cb
                                                    {
                                                        current_block = 0;
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else {
                            current_block = 1;
                        }
                    } else if (*p.offset(*pixel.offset(10) as isize) as i32) < c_b {
                        if (*p.offset(*pixel.offset(7) as isize) as i32) < c_b {
                            if (*p.offset(*pixel.offset(8) as isize) as i32) < c_b {
                                if (*p.offset(*pixel.offset(9) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(11) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(12) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(6) as isize) as i32) < c_b {
                                                if (*p.offset(*pixel.offset(5) as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(4) as isize) as i32)
                                                        < c_b
                                                    {
                                                        current_block = 0;
                                                    } else if (*p.offset(*pixel.offset(13) as isize)
                                                        as i32)
                                                        < c_b
                                                    {
                                                        current_block = 0;
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else if (*p.offset(*pixel.offset(13) as isize)
                                                    as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(14) as isize)
                                                        as i32)
                                                        < c_b
                                                    {
                                                        current_block = 0;
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else if (*p.offset(*pixel.offset(13) as isize) as i32)
                                                < c_b
                                            {
                                                if (*p.offset(*pixel.offset(14) as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(15) as isize)
                                                        as i32)
                                                        < c_b
                                                    {
                                                        current_block = 0;
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else {
                            current_block = 1;
                        }
                    } else {
                        current_block = 1;
                    }
                } else if (*p.offset(*pixel.offset(2) as isize) as i32) < c_b {
                    if *p.offset(*pixel.offset(9) as isize) as i32 > cb {
                        if *p.offset(*pixel.offset(10) as isize) as i32 > cb {
                            if *p.offset(*pixel.offset(11) as isize) as i32 > cb {
                                if *p.offset(*pixel.offset(12) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(13) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(14) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(15) as isize) as i32 > cb {
                                                current_block = 0;
                                            } else if *p.offset(*pixel.offset(6) as isize) as i32
                                                > cb
                                            {
                                                if *p.offset(*pixel.offset(7) as isize) as i32 > cb
                                                {
                                                    if *p.offset(*pixel.offset(8) as isize) as i32
                                                        > cb
                                                    {
                                                        current_block = 0;
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else if *p.offset(*pixel.offset(5) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(7) as isize) as i32 > cb
                                                {
                                                    if *p.offset(*pixel.offset(8) as isize) as i32
                                                        > cb
                                                    {
                                                        current_block = 0;
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else if *p.offset(*pixel.offset(4) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(5) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(7) as isize) as i32 > cb
                                                {
                                                    if *p.offset(*pixel.offset(8) as isize) as i32
                                                        > cb
                                                    {
                                                        current_block = 0;
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else if *p.offset(*pixel.offset(3) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(4) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(5) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(7) as isize) as i32 > cb
                                                {
                                                    if *p.offset(*pixel.offset(8) as isize) as i32
                                                        > cb
                                                    {
                                                        current_block = 0;
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else {
                            current_block = 1;
                        }
                    } else if (*p.offset(*pixel.offset(9) as isize) as i32) < c_b {
                        if (*p.offset(*pixel.offset(7) as isize) as i32) < c_b {
                            if (*p.offset(*pixel.offset(8) as isize) as i32) < c_b {
                                if (*p.offset(*pixel.offset(10) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(6) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(5) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(4) as isize) as i32) < c_b {
                                                if (*p.offset(*pixel.offset(3) as isize) as i32)
                                                    < c_b
                                                {
                                                    current_block = 0;
                                                } else if (*p.offset(*pixel.offset(11) as isize)
                                                    as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(12) as isize)
                                                        as i32)
                                                        < c_b
                                                    {
                                                        current_block = 0;
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else if (*p.offset(*pixel.offset(11) as isize) as i32)
                                                < c_b
                                            {
                                                if (*p.offset(*pixel.offset(12) as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(13) as isize)
                                                        as i32)
                                                        < c_b
                                                    {
                                                        current_block = 0;
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else if (*p.offset(*pixel.offset(11) as isize) as i32)
                                            < c_b
                                        {
                                            if (*p.offset(*pixel.offset(12) as isize) as i32) < c_b
                                            {
                                                if (*p.offset(*pixel.offset(13) as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(14) as isize)
                                                        as i32)
                                                        < c_b
                                                    {
                                                        current_block = 0;
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else if (*p.offset(*pixel.offset(11) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(12) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(13) as isize) as i32) < c_b
                                            {
                                                if (*p.offset(*pixel.offset(14) as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(15) as isize)
                                                        as i32)
                                                        < c_b
                                                    {
                                                        current_block = 0;
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else {
                            current_block = 1;
                        }
                    } else {
                        current_block = 1;
                    }
                } else if *p.offset(*pixel.offset(9) as isize) as i32 > cb {
                    if *p.offset(*pixel.offset(10) as isize) as i32 > cb {
                        if *p.offset(*pixel.offset(11) as isize) as i32 > cb {
                            if *p.offset(*pixel.offset(12) as isize) as i32 > cb {
                                if *p.offset(*pixel.offset(13) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(14) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(15) as isize) as i32 > cb {
                                            current_block = 0;
                                        } else if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(7) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(8) as isize) as i32 > cb
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else if *p.offset(*pixel.offset(5) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(7) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(8) as isize) as i32 > cb
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else if *p.offset(*pixel.offset(4) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(5) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(7) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(8) as isize) as i32 > cb
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else if *p.offset(*pixel.offset(3) as isize) as i32 > cb {
                                if *p.offset(*pixel.offset(4) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(5) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(7) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(8) as isize) as i32 > cb
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else {
                            current_block = 1;
                        }
                    } else {
                        current_block = 1;
                    }
                } else if (*p.offset(*pixel.offset(9) as isize) as i32) < c_b {
                    if (*p.offset(*pixel.offset(7) as isize) as i32) < c_b {
                        if (*p.offset(*pixel.offset(8) as isize) as i32) < c_b {
                            if (*p.offset(*pixel.offset(10) as isize) as i32) < c_b {
                                if (*p.offset(*pixel.offset(11) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(6) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(5) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(4) as isize) as i32) < c_b {
                                                if (*p.offset(*pixel.offset(3) as isize) as i32)
                                                    < c_b
                                                {
                                                    current_block = 0;
                                                } else if (*p.offset(*pixel.offset(12) as isize)
                                                    as i32)
                                                    < c_b
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else if (*p.offset(*pixel.offset(12) as isize) as i32)
                                                < c_b
                                            {
                                                if (*p.offset(*pixel.offset(13) as isize) as i32)
                                                    < c_b
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else if (*p.offset(*pixel.offset(12) as isize) as i32)
                                            < c_b
                                        {
                                            if (*p.offset(*pixel.offset(13) as isize) as i32) < c_b
                                            {
                                                if (*p.offset(*pixel.offset(14) as isize) as i32)
                                                    < c_b
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else if (*p.offset(*pixel.offset(12) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(13) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(14) as isize) as i32) < c_b
                                            {
                                                if (*p.offset(*pixel.offset(15) as isize) as i32)
                                                    < c_b
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else {
                            current_block = 1;
                        }
                    } else {
                        current_block = 1;
                    }
                } else {
                    current_block = 1;
                }
            } else if (*p.offset(*pixel.offset(1) as isize) as i32) < c_b {
                if *p.offset(*pixel.offset(8) as isize) as i32 > cb {
                    if *p.offset(*pixel.offset(9) as isize) as i32 > cb {
                        if *p.offset(*pixel.offset(10) as isize) as i32 > cb {
                            if *p.offset(*pixel.offset(11) as isize) as i32 > cb {
                                if *p.offset(*pixel.offset(12) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(13) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(14) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(15) as isize) as i32 > cb {
                                                current_block = 0;
                                            } else if *p.offset(*pixel.offset(6) as isize) as i32
                                                > cb
                                            {
                                                if *p.offset(*pixel.offset(7) as isize) as i32 > cb
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else if *p.offset(*pixel.offset(5) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(7) as isize) as i32 > cb
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else if *p.offset(*pixel.offset(4) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(5) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(7) as isize) as i32 > cb
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else if *p.offset(*pixel.offset(3) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(4) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(5) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(7) as isize) as i32 > cb
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else if *p.offset(*pixel.offset(2) as isize) as i32 > cb {
                                if *p.offset(*pixel.offset(3) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(4) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(5) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(7) as isize) as i32 > cb
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else {
                            current_block = 1;
                        }
                    } else {
                        current_block = 1;
                    }
                } else if (*p.offset(*pixel.offset(8) as isize) as i32) < c_b {
                    if (*p.offset(*pixel.offset(7) as isize) as i32) < c_b {
                        if (*p.offset(*pixel.offset(9) as isize) as i32) < c_b {
                            if (*p.offset(*pixel.offset(6) as isize) as i32) < c_b {
                                if (*p.offset(*pixel.offset(5) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(4) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(3) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(2) as isize) as i32) < c_b {
                                                current_block = 0;
                                            } else if (*p.offset(*pixel.offset(10) as isize) as i32)
                                                < c_b
                                            {
                                                if (*p.offset(*pixel.offset(11) as isize) as i32)
                                                    < c_b
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else if (*p.offset(*pixel.offset(10) as isize) as i32)
                                            < c_b
                                        {
                                            if (*p.offset(*pixel.offset(11) as isize) as i32) < c_b
                                            {
                                                if (*p.offset(*pixel.offset(12) as isize) as i32)
                                                    < c_b
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else if (*p.offset(*pixel.offset(10) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(11) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(12) as isize) as i32) < c_b
                                            {
                                                if (*p.offset(*pixel.offset(13) as isize) as i32)
                                                    < c_b
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else if (*p.offset(*pixel.offset(10) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(11) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(12) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(13) as isize) as i32) < c_b
                                            {
                                                if (*p.offset(*pixel.offset(14) as isize) as i32)
                                                    < c_b
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else if (*p.offset(*pixel.offset(10) as isize) as i32) < c_b {
                                if (*p.offset(*pixel.offset(11) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(12) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(13) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(14) as isize) as i32) < c_b
                                            {
                                                if (*p.offset(*pixel.offset(15) as isize) as i32)
                                                    < c_b
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else {
                            current_block = 1;
                        }
                    } else {
                        current_block = 1;
                    }
                } else {
                    current_block = 1;
                }
            } else if *p.offset(*pixel.offset(8) as isize) as i32 > cb {
                if *p.offset(*pixel.offset(9) as isize) as i32 > cb {
                    if *p.offset(*pixel.offset(10) as isize) as i32 > cb {
                        if *p.offset(*pixel.offset(11) as isize) as i32 > cb {
                            if *p.offset(*pixel.offset(12) as isize) as i32 > cb {
                                if *p.offset(*pixel.offset(13) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(14) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(15) as isize) as i32 > cb {
                                            current_block = 0;
                                        } else if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(7) as isize) as i32 > cb {
                                                current_block = 0;
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else if *p.offset(*pixel.offset(5) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(7) as isize) as i32 > cb {
                                                current_block = 0;
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else if *p.offset(*pixel.offset(4) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(5) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(7) as isize) as i32 > cb {
                                                current_block = 0;
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else if *p.offset(*pixel.offset(3) as isize) as i32 > cb {
                                if *p.offset(*pixel.offset(4) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(5) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(7) as isize) as i32 > cb {
                                                current_block = 0;
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else if *p.offset(*pixel.offset(2) as isize) as i32 > cb {
                            if *p.offset(*pixel.offset(3) as isize) as i32 > cb {
                                if *p.offset(*pixel.offset(4) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(5) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(7) as isize) as i32 > cb {
                                                current_block = 0;
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else {
                            current_block = 1;
                        }
                    } else {
                        current_block = 1;
                    }
                } else {
                    current_block = 1;
                }
            } else if (*p.offset(*pixel.offset(8) as isize) as i32) < c_b {
                if (*p.offset(*pixel.offset(7) as isize) as i32) < c_b {
                    if (*p.offset(*pixel.offset(9) as isize) as i32) < c_b {
                        if (*p.offset(*pixel.offset(10) as isize) as i32) < c_b {
                            if (*p.offset(*pixel.offset(6) as isize) as i32) < c_b {
                                if (*p.offset(*pixel.offset(5) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(4) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(3) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(2) as isize) as i32) < c_b {
                                                current_block = 0;
                                            } else if (*p.offset(*pixel.offset(11) as isize) as i32)
                                                < c_b
                                            {
                                                current_block = 0;
                                            } else {
                                                current_block = 1;
                                            }
                                        } else if (*p.offset(*pixel.offset(11) as isize) as i32)
                                            < c_b
                                        {
                                            if (*p.offset(*pixel.offset(12) as isize) as i32) < c_b
                                            {
                                                current_block = 0;
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else if (*p.offset(*pixel.offset(11) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(12) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(13) as isize) as i32) < c_b
                                            {
                                                current_block = 0;
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else if (*p.offset(*pixel.offset(11) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(12) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(13) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(14) as isize) as i32) < c_b
                                            {
                                                current_block = 0;
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else if (*p.offset(*pixel.offset(11) as isize) as i32) < c_b {
                                if (*p.offset(*pixel.offset(12) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(13) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(14) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(15) as isize) as i32) < c_b
                                            {
                                                current_block = 0;
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else {
                            current_block = 1;
                        }
                    } else {
                        current_block = 1;
                    }
                } else {
                    current_block = 1;
                }
            } else {
                current_block = 1;
            }
        } else if (*p.offset(*pixel.offset(0) as isize) as i32) < c_b {
            if *p.offset(*pixel.offset(1) as isize) as i32 > cb {
                if *p.offset(*pixel.offset(8) as isize) as i32 > cb {
                    if *p.offset(*pixel.offset(7) as isize) as i32 > cb {
                        if *p.offset(*pixel.offset(9) as isize) as i32 > cb {
                            if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                if *p.offset(*pixel.offset(5) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(4) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(3) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(2) as isize) as i32 > cb {
                                                current_block = 0;
                                            } else if *p.offset(*pixel.offset(10) as isize) as i32
                                                > cb
                                            {
                                                if *p.offset(*pixel.offset(11) as isize) as i32 > cb
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else if *p.offset(*pixel.offset(10) as isize) as i32 > cb
                                        {
                                            if *p.offset(*pixel.offset(11) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(12) as isize) as i32 > cb
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else if *p.offset(*pixel.offset(10) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(11) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(12) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(13) as isize) as i32 > cb
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else if *p.offset(*pixel.offset(10) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(11) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(12) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(13) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(14) as isize) as i32 > cb
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else if *p.offset(*pixel.offset(10) as isize) as i32 > cb {
                                if *p.offset(*pixel.offset(11) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(12) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(13) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(14) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(15) as isize) as i32 > cb
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else {
                            current_block = 1;
                        }
                    } else {
                        current_block = 1;
                    }
                } else if (*p.offset(*pixel.offset(8) as isize) as i32) < c_b {
                    if (*p.offset(*pixel.offset(9) as isize) as i32) < c_b {
                        if (*p.offset(*pixel.offset(10) as isize) as i32) < c_b {
                            if (*p.offset(*pixel.offset(11) as isize) as i32) < c_b {
                                if (*p.offset(*pixel.offset(12) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(13) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(14) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(15) as isize) as i32) < c_b
                                            {
                                                current_block = 0;
                                            } else if (*p.offset(*pixel.offset(6) as isize) as i32)
                                                < c_b
                                            {
                                                if (*p.offset(*pixel.offset(7) as isize) as i32)
                                                    < c_b
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else if (*p.offset(*pixel.offset(5) as isize) as i32)
                                            < c_b
                                        {
                                            if (*p.offset(*pixel.offset(6) as isize) as i32) < c_b {
                                                if (*p.offset(*pixel.offset(7) as isize) as i32)
                                                    < c_b
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else if (*p.offset(*pixel.offset(4) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(5) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(6) as isize) as i32) < c_b {
                                                if (*p.offset(*pixel.offset(7) as isize) as i32)
                                                    < c_b
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else if (*p.offset(*pixel.offset(3) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(4) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(5) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(6) as isize) as i32) < c_b {
                                                if (*p.offset(*pixel.offset(7) as isize) as i32)
                                                    < c_b
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else if (*p.offset(*pixel.offset(2) as isize) as i32) < c_b {
                                if (*p.offset(*pixel.offset(3) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(4) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(5) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(6) as isize) as i32) < c_b {
                                                if (*p.offset(*pixel.offset(7) as isize) as i32)
                                                    < c_b
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else {
                            current_block = 1;
                        }
                    } else {
                        current_block = 1;
                    }
                } else {
                    current_block = 1;
                }
            } else if (*p.offset(*pixel.offset(1) as isize) as i32) < c_b {
                if *p.offset(*pixel.offset(2) as isize) as i32 > cb {
                    if *p.offset(*pixel.offset(9) as isize) as i32 > cb {
                        if *p.offset(*pixel.offset(7) as isize) as i32 > cb {
                            if *p.offset(*pixel.offset(8) as isize) as i32 > cb {
                                if *p.offset(*pixel.offset(10) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(5) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(4) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(3) as isize) as i32 > cb
                                                {
                                                    current_block = 0;
                                                } else if *p.offset(*pixel.offset(11) as isize)
                                                    as i32
                                                    > cb
                                                {
                                                    if *p.offset(*pixel.offset(12) as isize) as i32
                                                        > cb
                                                    {
                                                        current_block = 0;
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else if *p.offset(*pixel.offset(11) as isize) as i32
                                                > cb
                                            {
                                                if *p.offset(*pixel.offset(12) as isize) as i32 > cb
                                                {
                                                    if *p.offset(*pixel.offset(13) as isize) as i32
                                                        > cb
                                                    {
                                                        current_block = 0;
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else if *p.offset(*pixel.offset(11) as isize) as i32 > cb
                                        {
                                            if *p.offset(*pixel.offset(12) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(13) as isize) as i32 > cb
                                                {
                                                    if *p.offset(*pixel.offset(14) as isize) as i32
                                                        > cb
                                                    {
                                                        current_block = 0;
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else if *p.offset(*pixel.offset(11) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(12) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(13) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(14) as isize) as i32 > cb
                                                {
                                                    if *p.offset(*pixel.offset(15) as isize) as i32
                                                        > cb
                                                    {
                                                        current_block = 0;
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else {
                            current_block = 1;
                        }
                    } else if (*p.offset(*pixel.offset(9) as isize) as i32) < c_b {
                        if (*p.offset(*pixel.offset(10) as isize) as i32) < c_b {
                            if (*p.offset(*pixel.offset(11) as isize) as i32) < c_b {
                                if (*p.offset(*pixel.offset(12) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(13) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(14) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(15) as isize) as i32) < c_b
                                            {
                                                current_block = 0;
                                            } else if (*p.offset(*pixel.offset(6) as isize) as i32)
                                                < c_b
                                            {
                                                if (*p.offset(*pixel.offset(7) as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(8) as isize) as i32)
                                                        < c_b
                                                    {
                                                        current_block = 0;
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else if (*p.offset(*pixel.offset(5) as isize) as i32)
                                            < c_b
                                        {
                                            if (*p.offset(*pixel.offset(6) as isize) as i32) < c_b {
                                                if (*p.offset(*pixel.offset(7) as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(8) as isize) as i32)
                                                        < c_b
                                                    {
                                                        current_block = 0;
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else if (*p.offset(*pixel.offset(4) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(5) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(6) as isize) as i32) < c_b {
                                                if (*p.offset(*pixel.offset(7) as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(8) as isize) as i32)
                                                        < c_b
                                                    {
                                                        current_block = 0;
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else if (*p.offset(*pixel.offset(3) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(4) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(5) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(6) as isize) as i32) < c_b {
                                                if (*p.offset(*pixel.offset(7) as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(8) as isize) as i32)
                                                        < c_b
                                                    {
                                                        current_block = 0;
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else {
                            current_block = 1;
                        }
                    } else {
                        current_block = 1;
                    }
                } else if (*p.offset(*pixel.offset(2) as isize) as i32) < c_b {
                    if *p.offset(*pixel.offset(3) as isize) as i32 > cb {
                        if *p.offset(*pixel.offset(10) as isize) as i32 > cb {
                            if *p.offset(*pixel.offset(7) as isize) as i32 > cb {
                                if *p.offset(*pixel.offset(8) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(9) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(11) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(5) as isize) as i32 > cb
                                                {
                                                    if *p.offset(*pixel.offset(4) as isize) as i32
                                                        > cb
                                                    {
                                                        current_block = 0;
                                                    } else if *p.offset(*pixel.offset(12) as isize)
                                                        as i32
                                                        > cb
                                                    {
                                                        if *p.offset(*pixel.offset(13) as isize)
                                                            as i32
                                                            > cb
                                                        {
                                                            current_block = 0;
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else if *p.offset(*pixel.offset(12) as isize)
                                                    as i32
                                                    > cb
                                                {
                                                    if *p.offset(*pixel.offset(13) as isize) as i32
                                                        > cb
                                                    {
                                                        if *p.offset(*pixel.offset(14) as isize)
                                                            as i32
                                                            > cb
                                                        {
                                                            current_block = 0;
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else if *p.offset(*pixel.offset(12) as isize) as i32
                                                > cb
                                            {
                                                if *p.offset(*pixel.offset(13) as isize) as i32 > cb
                                                {
                                                    if *p.offset(*pixel.offset(14) as isize) as i32
                                                        > cb
                                                    {
                                                        if *p.offset(*pixel.offset(15) as isize)
                                                            as i32
                                                            > cb
                                                        {
                                                            current_block = 0;
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else if (*p.offset(*pixel.offset(10) as isize) as i32) < c_b {
                            if (*p.offset(*pixel.offset(11) as isize) as i32) < c_b {
                                if (*p.offset(*pixel.offset(12) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(13) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(14) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(15) as isize) as i32) < c_b
                                            {
                                                current_block = 0;
                                            } else if (*p.offset(*pixel.offset(6) as isize) as i32)
                                                < c_b
                                            {
                                                if (*p.offset(*pixel.offset(7) as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(8) as isize) as i32)
                                                        < c_b
                                                    {
                                                        if (*p.offset(*pixel.offset(9) as isize)
                                                            as i32)
                                                            < c_b
                                                        {
                                                            current_block = 0;
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else if (*p.offset(*pixel.offset(5) as isize) as i32)
                                            < c_b
                                        {
                                            if (*p.offset(*pixel.offset(6) as isize) as i32) < c_b {
                                                if (*p.offset(*pixel.offset(7) as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(8) as isize) as i32)
                                                        < c_b
                                                    {
                                                        if (*p.offset(*pixel.offset(9) as isize)
                                                            as i32)
                                                            < c_b
                                                        {
                                                            current_block = 0;
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else if (*p.offset(*pixel.offset(4) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(5) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(6) as isize) as i32) < c_b {
                                                if (*p.offset(*pixel.offset(7) as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(8) as isize) as i32)
                                                        < c_b
                                                    {
                                                        if (*p.offset(*pixel.offset(9) as isize)
                                                            as i32)
                                                            < c_b
                                                        {
                                                            current_block = 0;
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else {
                            current_block = 1;
                        }
                    } else if (*p.offset(*pixel.offset(3) as isize) as i32) < c_b {
                        if *p.offset(*pixel.offset(4) as isize) as i32 > cb {
                            if *p.offset(*pixel.offset(13) as isize) as i32 > cb {
                                if *p.offset(*pixel.offset(7) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(8) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(9) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(10) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(11) as isize) as i32 > cb
                                                {
                                                    if *p.offset(*pixel.offset(12) as isize) as i32
                                                        > cb
                                                    {
                                                        if *p.offset(*pixel.offset(6) as isize)
                                                            as i32
                                                            > cb
                                                        {
                                                            if *p.offset(*pixel.offset(5) as isize)
                                                                as i32
                                                                > cb
                                                            {
                                                                current_block = 0;
                                                            } else if *p
                                                                .offset(*pixel.offset(14) as isize)
                                                                as i32
                                                                > cb
                                                            {
                                                                current_block = 0;
                                                            } else {
                                                                current_block = 1;
                                                            }
                                                        } else if *p
                                                            .offset(*pixel.offset(14) as isize)
                                                            as i32
                                                            > cb
                                                        {
                                                            if *p.offset(*pixel.offset(15) as isize)
                                                                as i32
                                                                > cb
                                                            {
                                                                current_block = 0;
                                                            } else {
                                                                current_block = 1;
                                                            }
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else if (*p.offset(*pixel.offset(13) as isize) as i32) < c_b {
                                if *p.offset(*pixel.offset(11) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(5) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(7) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(8) as isize) as i32 > cb
                                                {
                                                    if *p.offset(*pixel.offset(9) as isize) as i32
                                                        > cb
                                                    {
                                                        if *p.offset(*pixel.offset(10) as isize)
                                                            as i32
                                                            > cb
                                                        {
                                                            if *p.offset(*pixel.offset(12) as isize)
                                                                as i32
                                                                > cb
                                                            {
                                                                current_block = 0;
                                                            } else {
                                                                current_block = 1;
                                                            }
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else if (*p.offset(*pixel.offset(11) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(12) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(14) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(15) as isize) as i32) < c_b
                                            {
                                                current_block = 0;
                                            } else if (*p.offset(*pixel.offset(6) as isize) as i32)
                                                < c_b
                                            {
                                                if (*p.offset(*pixel.offset(7) as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(8) as isize) as i32)
                                                        < c_b
                                                    {
                                                        if (*p.offset(*pixel.offset(9) as isize)
                                                            as i32)
                                                            < c_b
                                                        {
                                                            if (*p
                                                                .offset(*pixel.offset(10) as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                current_block = 0;
                                                            } else {
                                                                current_block = 1;
                                                            }
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else if (*p.offset(*pixel.offset(5) as isize) as i32)
                                            < c_b
                                        {
                                            if (*p.offset(*pixel.offset(6) as isize) as i32) < c_b {
                                                if (*p.offset(*pixel.offset(7) as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(8) as isize) as i32)
                                                        < c_b
                                                    {
                                                        if (*p.offset(*pixel.offset(9) as isize)
                                                            as i32)
                                                            < c_b
                                                        {
                                                            if (*p
                                                                .offset(*pixel.offset(10) as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                current_block = 0;
                                                            } else {
                                                                current_block = 1;
                                                            }
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else if *p.offset(*pixel.offset(5) as isize) as i32 > cb {
                                if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(7) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(8) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(9) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(10) as isize) as i32 > cb
                                                {
                                                    if *p.offset(*pixel.offset(11) as isize) as i32
                                                        > cb
                                                    {
                                                        if *p.offset(*pixel.offset(12) as isize)
                                                            as i32
                                                            > cb
                                                        {
                                                            current_block = 0;
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else if (*p.offset(*pixel.offset(4) as isize) as i32) < c_b {
                            if *p.offset(*pixel.offset(5) as isize) as i32 > cb {
                                if *p.offset(*pixel.offset(14) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(7) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(8) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(9) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(10) as isize) as i32 > cb
                                                {
                                                    if *p.offset(*pixel.offset(11) as isize) as i32
                                                        > cb
                                                    {
                                                        if *p.offset(*pixel.offset(12) as isize)
                                                            as i32
                                                            > cb
                                                        {
                                                            if *p.offset(*pixel.offset(13) as isize)
                                                                as i32
                                                                > cb
                                                            {
                                                                if *p.offset(
                                                                    *pixel.offset(6) as isize
                                                                )
                                                                    as i32
                                                                    > cb
                                                                {
                                                                    current_block = 0;
                                                                } else if *p.offset(
                                                                    *pixel.offset(15) as isize,
                                                                )
                                                                    as i32
                                                                    > cb
                                                                {
                                                                    current_block = 0;
                                                                } else {
                                                                    current_block = 1;
                                                                }
                                                            } else {
                                                                current_block = 1;
                                                            }
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else if (*p.offset(*pixel.offset(14) as isize) as i32) < c_b {
                                    if *p.offset(*pixel.offset(12) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(7) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(8) as isize) as i32 > cb
                                                {
                                                    if *p.offset(*pixel.offset(9) as isize) as i32
                                                        > cb
                                                    {
                                                        if *p.offset(*pixel.offset(10) as isize)
                                                            as i32
                                                            > cb
                                                        {
                                                            if *p.offset(*pixel.offset(11) as isize)
                                                                as i32
                                                                > cb
                                                            {
                                                                if *p.offset(
                                                                    *pixel.offset(13) as isize
                                                                )
                                                                    as i32
                                                                    > cb
                                                                {
                                                                    current_block = 0;
                                                                } else {
                                                                    current_block = 1;
                                                                }
                                                            } else {
                                                                current_block = 1;
                                                            }
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else if (*p.offset(*pixel.offset(12) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(13) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(15) as isize) as i32) < c_b
                                            {
                                                current_block = 0;
                                            } else if (*p.offset(*pixel.offset(6) as isize) as i32)
                                                < c_b
                                            {
                                                if (*p.offset(*pixel.offset(7) as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(8) as isize) as i32)
                                                        < c_b
                                                    {
                                                        if (*p.offset(*pixel.offset(9) as isize)
                                                            as i32)
                                                            < c_b
                                                        {
                                                            if (*p
                                                                .offset(*pixel.offset(10) as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                if (*p.offset(
                                                                    *pixel.offset(11) as isize
                                                                )
                                                                    as i32)
                                                                    < c_b
                                                                {
                                                                    current_block = 0;
                                                                } else {
                                                                    current_block = 1;
                                                                }
                                                            } else {
                                                                current_block = 1;
                                                            }
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(7) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(8) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(9) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(10) as isize) as i32 > cb
                                                {
                                                    if *p.offset(*pixel.offset(11) as isize) as i32
                                                        > cb
                                                    {
                                                        if *p.offset(*pixel.offset(12) as isize)
                                                            as i32
                                                            > cb
                                                        {
                                                            if *p.offset(*pixel.offset(13) as isize)
                                                                as i32
                                                                > cb
                                                            {
                                                                current_block = 0;
                                                            } else {
                                                                current_block = 1;
                                                            }
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else if (*p.offset(*pixel.offset(5) as isize) as i32) < c_b {
                                if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                    if (*p.offset(*pixel.offset(15) as isize) as i32) < c_b {
                                        if *p.offset(*pixel.offset(13) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(7) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(8) as isize) as i32 > cb
                                                {
                                                    if *p.offset(*pixel.offset(9) as isize) as i32
                                                        > cb
                                                    {
                                                        if *p.offset(*pixel.offset(10) as isize)
                                                            as i32
                                                            > cb
                                                        {
                                                            if *p.offset(*pixel.offset(11) as isize)
                                                                as i32
                                                                > cb
                                                            {
                                                                if *p.offset(
                                                                    *pixel.offset(12) as isize
                                                                )
                                                                    as i32
                                                                    > cb
                                                                {
                                                                    if *p
                                                                        .offset(*pixel.offset(14)
                                                                            as isize)
                                                                        as i32
                                                                        > cb
                                                                    {
                                                                        current_block = 0;
                                                                    } else {
                                                                        current_block = 1;
                                                                    }
                                                                } else {
                                                                    current_block = 1;
                                                                }
                                                            } else {
                                                                current_block = 1;
                                                            }
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else if (*p.offset(*pixel.offset(13) as isize) as i32)
                                            < c_b
                                        {
                                            if (*p.offset(*pixel.offset(14) as isize) as i32) < c_b
                                            {
                                                current_block = 0;
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else if *p.offset(*pixel.offset(7) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(8) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(9) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(10) as isize) as i32 > cb
                                                {
                                                    if *p.offset(*pixel.offset(11) as isize) as i32
                                                        > cb
                                                    {
                                                        if *p.offset(*pixel.offset(12) as isize)
                                                            as i32
                                                            > cb
                                                        {
                                                            if *p.offset(*pixel.offset(13) as isize)
                                                                as i32
                                                                > cb
                                                            {
                                                                if *p.offset(
                                                                    *pixel.offset(14) as isize
                                                                )
                                                                    as i32
                                                                    > cb
                                                                {
                                                                    current_block = 0;
                                                                } else {
                                                                    current_block = 1;
                                                                }
                                                            } else {
                                                                current_block = 1;
                                                            }
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else if (*p.offset(*pixel.offset(6) as isize) as i32) < c_b {
                                    if *p.offset(*pixel.offset(7) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(14) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(8) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(9) as isize) as i32 > cb
                                                {
                                                    if *p.offset(*pixel.offset(10) as isize) as i32
                                                        > cb
                                                    {
                                                        if *p.offset(*pixel.offset(11) as isize)
                                                            as i32
                                                            > cb
                                                        {
                                                            if *p.offset(*pixel.offset(12) as isize)
                                                                as i32
                                                                > cb
                                                            {
                                                                if *p.offset(
                                                                    *pixel.offset(13) as isize
                                                                )
                                                                    as i32
                                                                    > cb
                                                                {
                                                                    if *p
                                                                        .offset(*pixel.offset(15)
                                                                            as isize)
                                                                        as i32
                                                                        > cb
                                                                    {
                                                                        current_block = 0;
                                                                    } else {
                                                                        current_block = 1;
                                                                    }
                                                                } else {
                                                                    current_block = 1;
                                                                }
                                                            } else {
                                                                current_block = 1;
                                                            }
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else if (*p.offset(*pixel.offset(14) as isize) as i32)
                                            < c_b
                                        {
                                            if (*p.offset(*pixel.offset(15) as isize) as i32) < c_b
                                            {
                                                current_block = 0;
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else if (*p.offset(*pixel.offset(7) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(8) as isize) as i32) < c_b {
                                            current_block = 0;
                                        } else if (*p.offset(*pixel.offset(15) as isize) as i32)
                                            < c_b
                                        {
                                            current_block = 0;
                                        } else {
                                            current_block = 1;
                                        }
                                    } else if (*p.offset(*pixel.offset(14) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(15) as isize) as i32) < c_b {
                                            current_block = 0;
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else if *p.offset(*pixel.offset(13) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(7) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(8) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(9) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(10) as isize) as i32 > cb
                                                {
                                                    if *p.offset(*pixel.offset(11) as isize) as i32
                                                        > cb
                                                    {
                                                        if *p.offset(*pixel.offset(12) as isize)
                                                            as i32
                                                            > cb
                                                        {
                                                            if *p.offset(*pixel.offset(14) as isize)
                                                                as i32
                                                                > cb
                                                            {
                                                                if *p.offset(
                                                                    *pixel.offset(15) as isize
                                                                )
                                                                    as i32
                                                                    > cb
                                                                {
                                                                    current_block = 0;
                                                                } else {
                                                                    current_block = 1;
                                                                }
                                                            } else {
                                                                current_block = 1;
                                                            }
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else if (*p.offset(*pixel.offset(13) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(14) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(15) as isize) as i32) < c_b {
                                            current_block = 0;
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else if *p.offset(*pixel.offset(12) as isize) as i32 > cb {
                                if *p.offset(*pixel.offset(7) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(8) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(9) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(10) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(11) as isize) as i32 > cb
                                                {
                                                    if *p.offset(*pixel.offset(13) as isize) as i32
                                                        > cb
                                                    {
                                                        if *p.offset(*pixel.offset(14) as isize)
                                                            as i32
                                                            > cb
                                                        {
                                                            if *p.offset(*pixel.offset(6) as isize)
                                                                as i32
                                                                > cb
                                                            {
                                                                current_block = 0;
                                                            } else if *p
                                                                .offset(*pixel.offset(15) as isize)
                                                                as i32
                                                                > cb
                                                            {
                                                                current_block = 0;
                                                            } else {
                                                                current_block = 1;
                                                            }
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else if (*p.offset(*pixel.offset(12) as isize) as i32) < c_b {
                                if (*p.offset(*pixel.offset(13) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(14) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(15) as isize) as i32) < c_b {
                                            current_block = 0;
                                        } else if (*p.offset(*pixel.offset(6) as isize) as i32)
                                            < c_b
                                        {
                                            if (*p.offset(*pixel.offset(7) as isize) as i32) < c_b {
                                                if (*p.offset(*pixel.offset(8) as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(9) as isize) as i32)
                                                        < c_b
                                                    {
                                                        if (*p.offset(*pixel.offset(10) as isize)
                                                            as i32)
                                                            < c_b
                                                        {
                                                            if (*p
                                                                .offset(*pixel.offset(11) as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                current_block = 0;
                                                            } else {
                                                                current_block = 1;
                                                            }
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else if *p.offset(*pixel.offset(11) as isize) as i32 > cb {
                            if *p.offset(*pixel.offset(7) as isize) as i32 > cb {
                                if *p.offset(*pixel.offset(8) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(9) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(10) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(12) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(13) as isize) as i32 > cb
                                                {
                                                    if *p.offset(*pixel.offset(6) as isize) as i32
                                                        > cb
                                                    {
                                                        if *p.offset(*pixel.offset(5) as isize)
                                                            as i32
                                                            > cb
                                                        {
                                                            current_block = 0;
                                                        } else if *p
                                                            .offset(*pixel.offset(14) as isize)
                                                            as i32
                                                            > cb
                                                        {
                                                            current_block = 0;
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else if *p.offset(*pixel.offset(14) as isize)
                                                        as i32
                                                        > cb
                                                    {
                                                        if *p.offset(*pixel.offset(15) as isize)
                                                            as i32
                                                            > cb
                                                        {
                                                            current_block = 0;
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else if (*p.offset(*pixel.offset(11) as isize) as i32) < c_b {
                            if (*p.offset(*pixel.offset(12) as isize) as i32) < c_b {
                                if (*p.offset(*pixel.offset(13) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(14) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(15) as isize) as i32) < c_b {
                                            current_block = 0;
                                        } else if (*p.offset(*pixel.offset(6) as isize) as i32)
                                            < c_b
                                        {
                                            if (*p.offset(*pixel.offset(7) as isize) as i32) < c_b {
                                                if (*p.offset(*pixel.offset(8) as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(9) as isize) as i32)
                                                        < c_b
                                                    {
                                                        if (*p.offset(*pixel.offset(10) as isize)
                                                            as i32)
                                                            < c_b
                                                        {
                                                            current_block = 0;
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else if (*p.offset(*pixel.offset(5) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(6) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(7) as isize) as i32) < c_b {
                                                if (*p.offset(*pixel.offset(8) as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(9) as isize) as i32)
                                                        < c_b
                                                    {
                                                        if (*p.offset(*pixel.offset(10) as isize)
                                                            as i32)
                                                            < c_b
                                                        {
                                                            current_block = 0;
                                                        } else {
                                                            current_block = 1;
                                                        }
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else {
                            current_block = 1;
                        }
                    } else if *p.offset(*pixel.offset(10) as isize) as i32 > cb {
                        if *p.offset(*pixel.offset(7) as isize) as i32 > cb {
                            if *p.offset(*pixel.offset(8) as isize) as i32 > cb {
                                if *p.offset(*pixel.offset(9) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(11) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(12) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(5) as isize) as i32 > cb
                                                {
                                                    if *p.offset(*pixel.offset(4) as isize) as i32
                                                        > cb
                                                    {
                                                        current_block = 0;
                                                    } else if *p.offset(*pixel.offset(13) as isize)
                                                        as i32
                                                        > cb
                                                    {
                                                        current_block = 0;
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else if *p.offset(*pixel.offset(13) as isize)
                                                    as i32
                                                    > cb
                                                {
                                                    if *p.offset(*pixel.offset(14) as isize) as i32
                                                        > cb
                                                    {
                                                        current_block = 0;
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else if *p.offset(*pixel.offset(13) as isize) as i32
                                                > cb
                                            {
                                                if *p.offset(*pixel.offset(14) as isize) as i32 > cb
                                                {
                                                    if *p.offset(*pixel.offset(15) as isize) as i32
                                                        > cb
                                                    {
                                                        current_block = 0;
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else {
                            current_block = 1;
                        }
                    } else if (*p.offset(*pixel.offset(10) as isize) as i32) < c_b {
                        if (*p.offset(*pixel.offset(11) as isize) as i32) < c_b {
                            if (*p.offset(*pixel.offset(12) as isize) as i32) < c_b {
                                if (*p.offset(*pixel.offset(13) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(14) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(15) as isize) as i32) < c_b {
                                            current_block = 0;
                                        } else if (*p.offset(*pixel.offset(6) as isize) as i32)
                                            < c_b
                                        {
                                            if (*p.offset(*pixel.offset(7) as isize) as i32) < c_b {
                                                if (*p.offset(*pixel.offset(8) as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(9) as isize) as i32)
                                                        < c_b
                                                    {
                                                        current_block = 0;
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else if (*p.offset(*pixel.offset(5) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(6) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(7) as isize) as i32) < c_b {
                                                if (*p.offset(*pixel.offset(8) as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(9) as isize) as i32)
                                                        < c_b
                                                    {
                                                        current_block = 0;
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else if (*p.offset(*pixel.offset(4) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(5) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(6) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(7) as isize) as i32) < c_b {
                                                if (*p.offset(*pixel.offset(8) as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(*pixel.offset(9) as isize) as i32)
                                                        < c_b
                                                    {
                                                        current_block = 0;
                                                    } else {
                                                        current_block = 1;
                                                    }
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else {
                            current_block = 1;
                        }
                    } else {
                        current_block = 1;
                    }
                } else if *p.offset(*pixel.offset(9) as isize) as i32 > cb {
                    if *p.offset(*pixel.offset(7) as isize) as i32 > cb {
                        if *p.offset(*pixel.offset(8) as isize) as i32 > cb {
                            if *p.offset(*pixel.offset(10) as isize) as i32 > cb {
                                if *p.offset(*pixel.offset(11) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(5) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(4) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(3) as isize) as i32 > cb
                                                {
                                                    current_block = 0;
                                                } else if *p.offset(*pixel.offset(12) as isize)
                                                    as i32
                                                    > cb
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else if *p.offset(*pixel.offset(12) as isize) as i32
                                                > cb
                                            {
                                                if *p.offset(*pixel.offset(13) as isize) as i32 > cb
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else if *p.offset(*pixel.offset(12) as isize) as i32 > cb
                                        {
                                            if *p.offset(*pixel.offset(13) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(14) as isize) as i32 > cb
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else if *p.offset(*pixel.offset(12) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(13) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(14) as isize) as i32 > cb {
                                                if *p.offset(*pixel.offset(15) as isize) as i32 > cb
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else {
                            current_block = 1;
                        }
                    } else {
                        current_block = 1;
                    }
                } else if (*p.offset(*pixel.offset(9) as isize) as i32) < c_b {
                    if (*p.offset(*pixel.offset(10) as isize) as i32) < c_b {
                        if (*p.offset(*pixel.offset(11) as isize) as i32) < c_b {
                            if (*p.offset(*pixel.offset(12) as isize) as i32) < c_b {
                                if (*p.offset(*pixel.offset(13) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(14) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(15) as isize) as i32) < c_b {
                                            current_block = 0;
                                        } else if (*p.offset(*pixel.offset(6) as isize) as i32)
                                            < c_b
                                        {
                                            if (*p.offset(*pixel.offset(7) as isize) as i32) < c_b {
                                                if (*p.offset(*pixel.offset(8) as isize) as i32)
                                                    < c_b
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else if (*p.offset(*pixel.offset(5) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(6) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(7) as isize) as i32) < c_b {
                                                if (*p.offset(*pixel.offset(8) as isize) as i32)
                                                    < c_b
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else if (*p.offset(*pixel.offset(4) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(5) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(6) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(7) as isize) as i32) < c_b {
                                                if (*p.offset(*pixel.offset(8) as isize) as i32)
                                                    < c_b
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else if (*p.offset(*pixel.offset(3) as isize) as i32) < c_b {
                                if (*p.offset(*pixel.offset(4) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(5) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(6) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(7) as isize) as i32) < c_b {
                                                if (*p.offset(*pixel.offset(8) as isize) as i32)
                                                    < c_b
                                                {
                                                    current_block = 0;
                                                } else {
                                                    current_block = 1;
                                                }
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else {
                            current_block = 1;
                        }
                    } else {
                        current_block = 1;
                    }
                } else {
                    current_block = 1;
                }
            } else if *p.offset(*pixel.offset(8) as isize) as i32 > cb {
                if *p.offset(*pixel.offset(7) as isize) as i32 > cb {
                    if *p.offset(*pixel.offset(9) as isize) as i32 > cb {
                        if *p.offset(*pixel.offset(10) as isize) as i32 > cb {
                            if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                                if *p.offset(*pixel.offset(5) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(4) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(3) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(2) as isize) as i32 > cb {
                                                current_block = 0;
                                            } else if *p.offset(*pixel.offset(11) as isize) as i32
                                                > cb
                                            {
                                                current_block = 0;
                                            } else {
                                                current_block = 1;
                                            }
                                        } else if *p.offset(*pixel.offset(11) as isize) as i32 > cb
                                        {
                                            if *p.offset(*pixel.offset(12) as isize) as i32 > cb {
                                                current_block = 0;
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else if *p.offset(*pixel.offset(11) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(12) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(13) as isize) as i32 > cb {
                                                current_block = 0;
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else if *p.offset(*pixel.offset(11) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(12) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(13) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(14) as isize) as i32 > cb {
                                                current_block = 0;
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else if *p.offset(*pixel.offset(11) as isize) as i32 > cb {
                                if *p.offset(*pixel.offset(12) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(13) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(14) as isize) as i32 > cb {
                                            if *p.offset(*pixel.offset(15) as isize) as i32 > cb {
                                                current_block = 0;
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else {
                            current_block = 1;
                        }
                    } else {
                        current_block = 1;
                    }
                } else {
                    current_block = 1;
                }
            } else if (*p.offset(*pixel.offset(8) as isize) as i32) < c_b {
                if (*p.offset(*pixel.offset(9) as isize) as i32) < c_b {
                    if (*p.offset(*pixel.offset(10) as isize) as i32) < c_b {
                        if (*p.offset(*pixel.offset(11) as isize) as i32) < c_b {
                            if (*p.offset(*pixel.offset(12) as isize) as i32) < c_b {
                                if (*p.offset(*pixel.offset(13) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(14) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(15) as isize) as i32) < c_b {
                                            current_block = 0;
                                        } else if (*p.offset(*pixel.offset(6) as isize) as i32)
                                            < c_b
                                        {
                                            if (*p.offset(*pixel.offset(7) as isize) as i32) < c_b {
                                                current_block = 0;
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else if (*p.offset(*pixel.offset(5) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(6) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(7) as isize) as i32) < c_b {
                                                current_block = 0;
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else if (*p.offset(*pixel.offset(4) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(5) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(6) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(7) as isize) as i32) < c_b {
                                                current_block = 0;
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else if (*p.offset(*pixel.offset(3) as isize) as i32) < c_b {
                                if (*p.offset(*pixel.offset(4) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(5) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(6) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(7) as isize) as i32) < c_b {
                                                current_block = 0;
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else if (*p.offset(*pixel.offset(2) as isize) as i32) < c_b {
                            if (*p.offset(*pixel.offset(3) as isize) as i32) < c_b {
                                if (*p.offset(*pixel.offset(4) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(5) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(6) as isize) as i32) < c_b {
                                            if (*p.offset(*pixel.offset(7) as isize) as i32) < c_b {
                                                current_block = 0;
                                            } else {
                                                current_block = 1;
                                            }
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else {
                            current_block = 1;
                        }
                    } else {
                        current_block = 1;
                    }
                } else {
                    current_block = 1;
                }
            } else {
                current_block = 1;
            }
        } else if *p.offset(*pixel.offset(7) as isize) as i32 > cb {
            if *p.offset(*pixel.offset(8) as isize) as i32 > cb {
                if *p.offset(*pixel.offset(9) as isize) as i32 > cb {
                    if *p.offset(*pixel.offset(6) as isize) as i32 > cb {
                        if *p.offset(*pixel.offset(5) as isize) as i32 > cb {
                            if *p.offset(*pixel.offset(4) as isize) as i32 > cb {
                                if *p.offset(*pixel.offset(3) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(2) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(1) as isize) as i32 > cb {
                                            current_block = 0;
                                        } else if *p.offset(*pixel.offset(10) as isize) as i32 > cb
                                        {
                                            current_block = 0;
                                        } else {
                                            current_block = 1;
                                        }
                                    } else if *p.offset(*pixel.offset(10) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(11) as isize) as i32 > cb {
                                            current_block = 0;
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else if *p.offset(*pixel.offset(10) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(11) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(12) as isize) as i32 > cb {
                                            current_block = 0;
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else if *p.offset(*pixel.offset(10) as isize) as i32 > cb {
                                if *p.offset(*pixel.offset(11) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(12) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(13) as isize) as i32 > cb {
                                            current_block = 0;
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else if *p.offset(*pixel.offset(10) as isize) as i32 > cb {
                            if *p.offset(*pixel.offset(11) as isize) as i32 > cb {
                                if *p.offset(*pixel.offset(12) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(13) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(14) as isize) as i32 > cb {
                                            current_block = 0;
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else {
                            current_block = 1;
                        }
                    } else if *p.offset(*pixel.offset(10) as isize) as i32 > cb {
                        if *p.offset(*pixel.offset(11) as isize) as i32 > cb {
                            if *p.offset(*pixel.offset(12) as isize) as i32 > cb {
                                if *p.offset(*pixel.offset(13) as isize) as i32 > cb {
                                    if *p.offset(*pixel.offset(14) as isize) as i32 > cb {
                                        if *p.offset(*pixel.offset(15) as isize) as i32 > cb {
                                            current_block = 0;
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else {
                            current_block = 1;
                        }
                    } else {
                        current_block = 1;
                    }
                } else {
                    current_block = 1;
                }
            } else {
                current_block = 1;
            }
        } else if (*p.offset(*pixel.offset(7) as isize) as i32) < c_b {
            if (*p.offset(*pixel.offset(8) as isize) as i32) < c_b {
                if (*p.offset(*pixel.offset(9) as isize) as i32) < c_b {
                    if (*p.offset(*pixel.offset(6) as isize) as i32) < c_b {
                        if (*p.offset(*pixel.offset(5) as isize) as i32) < c_b {
                            if (*p.offset(*pixel.offset(4) as isize) as i32) < c_b {
                                if (*p.offset(*pixel.offset(3) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(2) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(1) as isize) as i32) < c_b {
                                            current_block = 0;
                                        } else if (*p.offset(*pixel.offset(10) as isize) as i32)
                                            < c_b
                                        {
                                            current_block = 0;
                                        } else {
                                            current_block = 1;
                                        }
                                    } else if (*p.offset(*pixel.offset(10) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(11) as isize) as i32) < c_b {
                                            current_block = 0;
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else if (*p.offset(*pixel.offset(10) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(11) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(12) as isize) as i32) < c_b {
                                            current_block = 0;
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else if (*p.offset(*pixel.offset(10) as isize) as i32) < c_b {
                                if (*p.offset(*pixel.offset(11) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(12) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(13) as isize) as i32) < c_b {
                                            current_block = 0;
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else if (*p.offset(*pixel.offset(10) as isize) as i32) < c_b {
                            if (*p.offset(*pixel.offset(11) as isize) as i32) < c_b {
                                if (*p.offset(*pixel.offset(12) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(13) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(14) as isize) as i32) < c_b {
                                            current_block = 0;
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else {
                            current_block = 1;
                        }
                    } else if (*p.offset(*pixel.offset(10) as isize) as i32) < c_b {
                        if (*p.offset(*pixel.offset(11) as isize) as i32) < c_b {
                            if (*p.offset(*pixel.offset(12) as isize) as i32) < c_b {
                                if (*p.offset(*pixel.offset(13) as isize) as i32) < c_b {
                                    if (*p.offset(*pixel.offset(14) as isize) as i32) < c_b {
                                        if (*p.offset(*pixel.offset(15) as isize) as i32) < c_b {
                                            current_block = 0;
                                        } else {
                                            current_block = 1;
                                        }
                                    } else {
                                        current_block = 1;
                                    }
                                } else {
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                        } else {
                            current_block = 1;
                        }
                    } else {
                        current_block = 1;
                    }
                } else {
                    current_block = 1;
                }
            } else {
                current_block = 1;
            }
        } else {
            current_block = 1;
        }
        match current_block {
            1 => {
                bmax = b;
            }
            _ => {
                bmin = b;
            }
        }
        if bmin == bmax - 1 || bmin == bmax {
            return bmin;
        }
        b = (bmin + bmax) / 2;
    }
}
unsafe extern "C-unwind" fn make_offsets(pixel: *mut i32, row_stride: i32) {
    *pixel.offset(0) = 0 + row_stride * 3;
    *pixel.offset(1) = 1 + row_stride * 3;
    *pixel.offset(2) = 2 + row_stride * 2;
    *pixel.offset(3) = 3 + row_stride * 1;
    *pixel.offset(4) = 3 + row_stride * 0;
    *pixel.offset(5) = 3 + row_stride * -1;
    *pixel.offset(6) = 2 + row_stride * -2;
    *pixel.offset(7) = 1 + row_stride * -3;
    *pixel.offset(8) = 0 + row_stride * -3;
    *pixel.offset(9) = -1 + row_stride * -3;
    *pixel.offset(10) = -2 + row_stride * -2;
    *pixel.offset(11) = -3 + row_stride * -1;
    *pixel.offset(12) = -3 + row_stride * 0;
    *pixel.offset(13) = -3 + row_stride * 1;
    *pixel.offset(14) = -2 + row_stride * 2;
    *pixel.offset(15) = -1 + row_stride * 3;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_fast9_score")]
pub unsafe extern "C-unwind" fn aom_fast9_score(
    i: *const byte,
    stride: i32,
    corners: *const xy,
    num_corners: i32,
    b: i32,
) -> *mut i32 {
    let scores: *mut i32 =
        malloc((::core::mem::size_of::<i32>() as usize).wrapping_mul(num_corners as usize))
            as *mut i32;
    let mut n: i32 = 0;
    let mut pixel: [i32; 16] = [0; 16];
    if scores.is_null() {
        return 0 as *mut i32;
    }
    make_offsets(pixel.as_mut_ptr(), stride);
    n = 0;
    while n < num_corners {
        *scores.offset(n as isize) = fast9_corner_score(
            i.offset(((*corners.offset(n as isize)).y * stride) as isize)
                .offset((*corners.offset(n as isize)).x as isize),
            pixel.as_mut_ptr() as *const i32,
            b,
        );
        n += 1;
    }
    return scores;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_fast9_detect")]
pub unsafe extern "C-unwind" fn aom_fast9_detect(
    im: *const byte,
    xsize: i32,
    ysize: i32,
    stride: i32,
    b: i32,
    ret_num_corners: *mut i32,
) -> *mut xy {
    let mut num_corners: i32 = 0;
    let mut ret_corners: *mut xy = 0 as *mut xy;
    let mut rsize: i32 = 512;
    let mut pixel: [i32; 16] = [0; 16];
    let mut x: i32 = 0;
    let mut y: i32 = 0;
    ret_corners =
        malloc((::core::mem::size_of::<xy>() as usize).wrapping_mul(rsize as usize)) as *mut xy;
    if ret_corners.is_null() {
        return 0 as *mut xy;
    }
    make_offsets(pixel.as_mut_ptr(), stride);
    y = 3;
    while y < ysize - 3 {
        let mut current_block_218: u64;
        x = 3;
        while x < xsize - 3 {
            let p: *const byte = im.offset((y * stride) as isize).offset(x as isize);
            let cb: i32 = *p as i32 + b;
            let c_b: i32 = *p as i32 - b;
            if *p.offset(pixel[0] as isize) as i32 > cb {
                if *p.offset(pixel[1] as isize) as i32 > cb {
                    if *p.offset(pixel[2] as isize) as i32 > cb {
                        if *p.offset(pixel[3] as isize) as i32 > cb {
                            if *p.offset(pixel[4] as isize) as i32 > cb {
                                if *p.offset(pixel[5] as isize) as i32 > cb {
                                    if *p.offset(pixel[6] as isize) as i32 > cb {
                                        if *p.offset(pixel[7] as isize) as i32 > cb {
                                            if *p.offset(pixel[8] as isize) as i32 > cb {
                                                current_block_218 = 2;
                                            } else if *p.offset(pixel[15] as isize) as i32 > cb {
                                                current_block_218 = 2;
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                            if *p.offset(pixel[14] as isize) as i32 > cb {
                                                if *p.offset(pixel[15] as isize) as i32 > cb {
                                                    current_block_218 = 2;
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else if (*p.offset(pixel[14] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[8] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[9] as isize) as i32) < c_b {
                                                        if (*p.offset(pixel[10] as isize) as i32)
                                                            < c_b
                                                        {
                                                            if (*p.offset(pixel[11] as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                if (*p.offset(pixel[12] as isize)
                                                                    as i32)
                                                                    < c_b
                                                                {
                                                                    if (*p
                                                                        .offset(pixel[13] as isize)
                                                                        as i32)
                                                                        < c_b
                                                                    {
                                                                        if (*p.offset(
                                                                            pixel[15] as isize,
                                                                        )
                                                                            as i32)
                                                                            < c_b
                                                                        {
                                                                            current_block_218 = 2;
                                                                        } else {
                                                                            current_block_218 = 3;
                                                                        }
                                                                    } else {
                                                                        current_block_218 = 3;
                                                                    }
                                                                } else {
                                                                    current_block_218 = 3;
                                                                }
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else if *p.offset(pixel[14] as isize) as i32 > cb {
                                            if *p.offset(pixel[15] as isize) as i32 > cb {
                                                current_block_218 = 2;
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                        if *p.offset(pixel[15] as isize) as i32 > cb {
                                            if *p.offset(pixel[13] as isize) as i32 > cb {
                                                if *p.offset(pixel[14] as isize) as i32 > cb {
                                                    current_block_218 = 2;
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else if (*p.offset(pixel[13] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[8] as isize) as i32) < c_b {
                                                        if (*p.offset(pixel[9] as isize) as i32)
                                                            < c_b
                                                        {
                                                            if (*p.offset(pixel[10] as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                if (*p.offset(pixel[11] as isize)
                                                                    as i32)
                                                                    < c_b
                                                                {
                                                                    if (*p
                                                                        .offset(pixel[12] as isize)
                                                                        as i32)
                                                                        < c_b
                                                                    {
                                                                        if (*p.offset(
                                                                            pixel[14] as isize,
                                                                        )
                                                                            as i32)
                                                                            < c_b
                                                                        {
                                                                            current_block_218 = 2;
                                                                        } else {
                                                                            current_block_218 = 3;
                                                                        }
                                                                    } else {
                                                                        current_block_218 = 3;
                                                                    }
                                                                } else {
                                                                    current_block_218 = 3;
                                                                }
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[8] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[9] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[10] as isize) as i32) < c_b
                                                    {
                                                        if (*p.offset(pixel[11] as isize) as i32)
                                                            < c_b
                                                        {
                                                            if (*p.offset(pixel[12] as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                if (*p.offset(pixel[13] as isize)
                                                                    as i32)
                                                                    < c_b
                                                                {
                                                                    if (*p
                                                                        .offset(pixel[14] as isize)
                                                                        as i32)
                                                                        < c_b
                                                                    {
                                                                        current_block_218 = 2;
                                                                    } else {
                                                                        current_block_218 = 3;
                                                                    }
                                                                } else {
                                                                    current_block_218 = 3;
                                                                }
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else if *p.offset(pixel[13] as isize) as i32 > cb {
                                        if *p.offset(pixel[14] as isize) as i32 > cb {
                                            if *p.offset(pixel[15] as isize) as i32 > cb {
                                                current_block_218 = 2;
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else if (*p.offset(pixel[13] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[8] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[9] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[10] as isize) as i32) < c_b
                                                    {
                                                        if (*p.offset(pixel[11] as isize) as i32)
                                                            < c_b
                                                        {
                                                            if (*p.offset(pixel[12] as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                if (*p.offset(pixel[14] as isize)
                                                                    as i32)
                                                                    < c_b
                                                                {
                                                                    if (*p
                                                                        .offset(pixel[15] as isize)
                                                                        as i32)
                                                                        < c_b
                                                                    {
                                                                        current_block_218 = 2;
                                                                    } else {
                                                                        current_block_218 = 3;
                                                                    }
                                                                } else {
                                                                    current_block_218 = 3;
                                                                }
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else if (*p.offset(pixel[5] as isize) as i32) < c_b {
                                    if *p.offset(pixel[14] as isize) as i32 > cb {
                                        if *p.offset(pixel[12] as isize) as i32 > cb {
                                            if *p.offset(pixel[13] as isize) as i32 > cb {
                                                if *p.offset(pixel[15] as isize) as i32 > cb {
                                                    current_block_218 = 2;
                                                } else if *p.offset(pixel[6] as isize) as i32 > cb {
                                                    if *p.offset(pixel[7] as isize) as i32 > cb {
                                                        if *p.offset(pixel[8] as isize) as i32 > cb
                                                        {
                                                            if *p.offset(pixel[9] as isize) as i32
                                                                > cb
                                                            {
                                                                if *p.offset(pixel[10] as isize)
                                                                    as i32
                                                                    > cb
                                                                {
                                                                    if *p.offset(pixel[11] as isize)
                                                                        as i32
                                                                        > cb
                                                                    {
                                                                        current_block_218 = 2;
                                                                    } else {
                                                                        current_block_218 = 3;
                                                                    }
                                                                } else {
                                                                    current_block_218 = 3;
                                                                }
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else if (*p.offset(pixel[12] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[8] as isize) as i32) < c_b {
                                                        if (*p.offset(pixel[9] as isize) as i32)
                                                            < c_b
                                                        {
                                                            if (*p.offset(pixel[10] as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                if (*p.offset(pixel[11] as isize)
                                                                    as i32)
                                                                    < c_b
                                                                {
                                                                    if (*p
                                                                        .offset(pixel[13] as isize)
                                                                        as i32)
                                                                        < c_b
                                                                    {
                                                                        current_block_218 = 2;
                                                                    } else {
                                                                        current_block_218 = 3;
                                                                    }
                                                                } else {
                                                                    current_block_218 = 3;
                                                                }
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else if (*p.offset(pixel[14] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[8] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[9] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[10] as isize) as i32) < c_b
                                                    {
                                                        if (*p.offset(pixel[11] as isize) as i32)
                                                            < c_b
                                                        {
                                                            if (*p.offset(pixel[12] as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                if (*p.offset(pixel[13] as isize)
                                                                    as i32)
                                                                    < c_b
                                                                {
                                                                    if (*p.offset(pixel[6] as isize)
                                                                        as i32)
                                                                        < c_b
                                                                    {
                                                                        current_block_218 = 2;
                                                                    } else if (*p
                                                                        .offset(pixel[15] as isize)
                                                                        as i32)
                                                                        < c_b
                                                                    {
                                                                        current_block_218 = 2;
                                                                    } else {
                                                                        current_block_218 = 3;
                                                                    }
                                                                } else {
                                                                    current_block_218 = 3;
                                                                }
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[8] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[9] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[10] as isize) as i32) < c_b
                                                    {
                                                        if (*p.offset(pixel[11] as isize) as i32)
                                                            < c_b
                                                        {
                                                            if (*p.offset(pixel[12] as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                if (*p.offset(pixel[13] as isize)
                                                                    as i32)
                                                                    < c_b
                                                                {
                                                                    current_block_218 = 2;
                                                                } else {
                                                                    current_block_218 = 3;
                                                                }
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else if *p.offset(pixel[12] as isize) as i32 > cb {
                                    if *p.offset(pixel[13] as isize) as i32 > cb {
                                        if *p.offset(pixel[14] as isize) as i32 > cb {
                                            if *p.offset(pixel[15] as isize) as i32 > cb {
                                                current_block_218 = 2;
                                            } else if *p.offset(pixel[6] as isize) as i32 > cb {
                                                if *p.offset(pixel[7] as isize) as i32 > cb {
                                                    if *p.offset(pixel[8] as isize) as i32 > cb {
                                                        if *p.offset(pixel[9] as isize) as i32 > cb
                                                        {
                                                            if *p.offset(pixel[10] as isize) as i32
                                                                > cb
                                                            {
                                                                if *p.offset(pixel[11] as isize)
                                                                    as i32
                                                                    > cb
                                                                {
                                                                    current_block_218 = 2;
                                                                } else {
                                                                    current_block_218 = 3;
                                                                }
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else if (*p.offset(pixel[12] as isize) as i32) < c_b {
                                    if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[8] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[9] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[10] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[11] as isize) as i32) < c_b
                                                    {
                                                        if (*p.offset(pixel[13] as isize) as i32)
                                                            < c_b
                                                        {
                                                            if (*p.offset(pixel[14] as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                if (*p.offset(pixel[6] as isize)
                                                                    as i32)
                                                                    < c_b
                                                                {
                                                                    current_block_218 = 2;
                                                                } else if (*p
                                                                    .offset(pixel[15] as isize)
                                                                    as i32)
                                                                    < c_b
                                                                {
                                                                    current_block_218 = 2;
                                                                } else {
                                                                    current_block_218 = 3;
                                                                }
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else if (*p.offset(pixel[4] as isize) as i32) < c_b {
                                if *p.offset(pixel[13] as isize) as i32 > cb {
                                    if *p.offset(pixel[11] as isize) as i32 > cb {
                                        if *p.offset(pixel[12] as isize) as i32 > cb {
                                            if *p.offset(pixel[14] as isize) as i32 > cb {
                                                if *p.offset(pixel[15] as isize) as i32 > cb {
                                                    current_block_218 = 2;
                                                } else if *p.offset(pixel[6] as isize) as i32 > cb {
                                                    if *p.offset(pixel[7] as isize) as i32 > cb {
                                                        if *p.offset(pixel[8] as isize) as i32 > cb
                                                        {
                                                            if *p.offset(pixel[9] as isize) as i32
                                                                > cb
                                                            {
                                                                if *p.offset(pixel[10] as isize)
                                                                    as i32
                                                                    > cb
                                                                {
                                                                    current_block_218 = 2;
                                                                } else {
                                                                    current_block_218 = 3;
                                                                }
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else if *p.offset(pixel[5] as isize) as i32 > cb {
                                                if *p.offset(pixel[6] as isize) as i32 > cb {
                                                    if *p.offset(pixel[7] as isize) as i32 > cb {
                                                        if *p.offset(pixel[8] as isize) as i32 > cb
                                                        {
                                                            if *p.offset(pixel[9] as isize) as i32
                                                                > cb
                                                            {
                                                                if *p.offset(pixel[10] as isize)
                                                                    as i32
                                                                    > cb
                                                                {
                                                                    current_block_218 = 2;
                                                                } else {
                                                                    current_block_218 = 3;
                                                                }
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else if (*p.offset(pixel[11] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[5] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[8] as isize) as i32) < c_b {
                                                        if (*p.offset(pixel[9] as isize) as i32)
                                                            < c_b
                                                        {
                                                            if (*p.offset(pixel[10] as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                if (*p.offset(pixel[12] as isize)
                                                                    as i32)
                                                                    < c_b
                                                                {
                                                                    current_block_218 = 2;
                                                                } else {
                                                                    current_block_218 = 3;
                                                                }
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else if (*p.offset(pixel[13] as isize) as i32) < c_b {
                                    if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[8] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[9] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[10] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[11] as isize) as i32) < c_b
                                                    {
                                                        if (*p.offset(pixel[12] as isize) as i32)
                                                            < c_b
                                                        {
                                                            if (*p.offset(pixel[6] as isize) as i32)
                                                                < c_b
                                                            {
                                                                if (*p.offset(pixel[5] as isize)
                                                                    as i32)
                                                                    < c_b
                                                                {
                                                                    current_block_218 = 2;
                                                                } else if (*p
                                                                    .offset(pixel[14] as isize)
                                                                    as i32)
                                                                    < c_b
                                                                {
                                                                    current_block_218 = 2;
                                                                } else {
                                                                    current_block_218 = 3;
                                                                }
                                                            } else if (*p.offset(pixel[14] as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                if (*p.offset(pixel[15] as isize)
                                                                    as i32)
                                                                    < c_b
                                                                {
                                                                    current_block_218 = 2;
                                                                } else {
                                                                    current_block_218 = 3;
                                                                }
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else if (*p.offset(pixel[5] as isize) as i32) < c_b {
                                    if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[8] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[9] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[10] as isize) as i32) < c_b
                                                    {
                                                        if (*p.offset(pixel[11] as isize) as i32)
                                                            < c_b
                                                        {
                                                            if (*p.offset(pixel[12] as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                current_block_218 = 2;
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else if *p.offset(pixel[11] as isize) as i32 > cb {
                                if *p.offset(pixel[12] as isize) as i32 > cb {
                                    if *p.offset(pixel[13] as isize) as i32 > cb {
                                        if *p.offset(pixel[14] as isize) as i32 > cb {
                                            if *p.offset(pixel[15] as isize) as i32 > cb {
                                                current_block_218 = 2;
                                            } else if *p.offset(pixel[6] as isize) as i32 > cb {
                                                if *p.offset(pixel[7] as isize) as i32 > cb {
                                                    if *p.offset(pixel[8] as isize) as i32 > cb {
                                                        if *p.offset(pixel[9] as isize) as i32 > cb
                                                        {
                                                            if *p.offset(pixel[10] as isize) as i32
                                                                > cb
                                                            {
                                                                current_block_218 = 2;
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else if *p.offset(pixel[5] as isize) as i32 > cb {
                                            if *p.offset(pixel[6] as isize) as i32 > cb {
                                                if *p.offset(pixel[7] as isize) as i32 > cb {
                                                    if *p.offset(pixel[8] as isize) as i32 > cb {
                                                        if *p.offset(pixel[9] as isize) as i32 > cb
                                                        {
                                                            if *p.offset(pixel[10] as isize) as i32
                                                                > cb
                                                            {
                                                                current_block_218 = 2;
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else if (*p.offset(pixel[11] as isize) as i32) < c_b {
                                if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                    if (*p.offset(pixel[8] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[9] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[10] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[12] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[13] as isize) as i32) < c_b
                                                    {
                                                        if (*p.offset(pixel[6] as isize) as i32)
                                                            < c_b
                                                        {
                                                            if (*p.offset(pixel[5] as isize) as i32)
                                                                < c_b
                                                            {
                                                                current_block_218 = 2;
                                                            } else if (*p.offset(pixel[14] as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                current_block_218 = 2;
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else if (*p.offset(pixel[14] as isize)
                                                            as i32)
                                                            < c_b
                                                        {
                                                            if (*p.offset(pixel[15] as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                current_block_218 = 2;
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else {
                                current_block_218 = 3;
                            }
                        } else if (*p.offset(pixel[3] as isize) as i32) < c_b {
                            if *p.offset(pixel[10] as isize) as i32 > cb {
                                if *p.offset(pixel[11] as isize) as i32 > cb {
                                    if *p.offset(pixel[12] as isize) as i32 > cb {
                                        if *p.offset(pixel[13] as isize) as i32 > cb {
                                            if *p.offset(pixel[14] as isize) as i32 > cb {
                                                if *p.offset(pixel[15] as isize) as i32 > cb {
                                                    current_block_218 = 2;
                                                } else if *p.offset(pixel[6] as isize) as i32 > cb {
                                                    if *p.offset(pixel[7] as isize) as i32 > cb {
                                                        if *p.offset(pixel[8] as isize) as i32 > cb
                                                        {
                                                            if *p.offset(pixel[9] as isize) as i32
                                                                > cb
                                                            {
                                                                current_block_218 = 2;
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else if *p.offset(pixel[5] as isize) as i32 > cb {
                                                if *p.offset(pixel[6] as isize) as i32 > cb {
                                                    if *p.offset(pixel[7] as isize) as i32 > cb {
                                                        if *p.offset(pixel[8] as isize) as i32 > cb
                                                        {
                                                            if *p.offset(pixel[9] as isize) as i32
                                                                > cb
                                                            {
                                                                current_block_218 = 2;
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else if *p.offset(pixel[4] as isize) as i32 > cb {
                                            if *p.offset(pixel[5] as isize) as i32 > cb {
                                                if *p.offset(pixel[6] as isize) as i32 > cb {
                                                    if *p.offset(pixel[7] as isize) as i32 > cb {
                                                        if *p.offset(pixel[8] as isize) as i32 > cb
                                                        {
                                                            if *p.offset(pixel[9] as isize) as i32
                                                                > cb
                                                            {
                                                                current_block_218 = 2;
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else if (*p.offset(pixel[10] as isize) as i32) < c_b {
                                if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                    if (*p.offset(pixel[8] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[9] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[11] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[5] as isize) as i32) < c_b {
                                                        if (*p.offset(pixel[4] as isize) as i32)
                                                            < c_b
                                                        {
                                                            current_block_218 = 2;
                                                        } else if (*p.offset(pixel[12] as isize)
                                                            as i32)
                                                            < c_b
                                                        {
                                                            if (*p.offset(pixel[13] as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                current_block_218 = 2;
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else if (*p.offset(pixel[12] as isize) as i32)
                                                        < c_b
                                                    {
                                                        if (*p.offset(pixel[13] as isize) as i32)
                                                            < c_b
                                                        {
                                                            if (*p.offset(pixel[14] as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                current_block_218 = 2;
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else if (*p.offset(pixel[12] as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(pixel[13] as isize) as i32) < c_b
                                                    {
                                                        if (*p.offset(pixel[14] as isize) as i32)
                                                            < c_b
                                                        {
                                                            if (*p.offset(pixel[15] as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                current_block_218 = 2;
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else {
                                current_block_218 = 3;
                            }
                        } else if *p.offset(pixel[10] as isize) as i32 > cb {
                            if *p.offset(pixel[11] as isize) as i32 > cb {
                                if *p.offset(pixel[12] as isize) as i32 > cb {
                                    if *p.offset(pixel[13] as isize) as i32 > cb {
                                        if *p.offset(pixel[14] as isize) as i32 > cb {
                                            if *p.offset(pixel[15] as isize) as i32 > cb {
                                                current_block_218 = 2;
                                            } else if *p.offset(pixel[6] as isize) as i32 > cb {
                                                if *p.offset(pixel[7] as isize) as i32 > cb {
                                                    if *p.offset(pixel[8] as isize) as i32 > cb {
                                                        if *p.offset(pixel[9] as isize) as i32 > cb
                                                        {
                                                            current_block_218 = 2;
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else if *p.offset(pixel[5] as isize) as i32 > cb {
                                            if *p.offset(pixel[6] as isize) as i32 > cb {
                                                if *p.offset(pixel[7] as isize) as i32 > cb {
                                                    if *p.offset(pixel[8] as isize) as i32 > cb {
                                                        if *p.offset(pixel[9] as isize) as i32 > cb
                                                        {
                                                            current_block_218 = 2;
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else if *p.offset(pixel[4] as isize) as i32 > cb {
                                        if *p.offset(pixel[5] as isize) as i32 > cb {
                                            if *p.offset(pixel[6] as isize) as i32 > cb {
                                                if *p.offset(pixel[7] as isize) as i32 > cb {
                                                    if *p.offset(pixel[8] as isize) as i32 > cb {
                                                        if *p.offset(pixel[9] as isize) as i32 > cb
                                                        {
                                                            current_block_218 = 2;
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else {
                                current_block_218 = 3;
                            }
                        } else if (*p.offset(pixel[10] as isize) as i32) < c_b {
                            if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                if (*p.offset(pixel[8] as isize) as i32) < c_b {
                                    if (*p.offset(pixel[9] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[11] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[12] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[5] as isize) as i32) < c_b {
                                                        if (*p.offset(pixel[4] as isize) as i32)
                                                            < c_b
                                                        {
                                                            current_block_218 = 2;
                                                        } else if (*p.offset(pixel[13] as isize)
                                                            as i32)
                                                            < c_b
                                                        {
                                                            current_block_218 = 2;
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else if (*p.offset(pixel[13] as isize) as i32)
                                                        < c_b
                                                    {
                                                        if (*p.offset(pixel[14] as isize) as i32)
                                                            < c_b
                                                        {
                                                            current_block_218 = 2;
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else if (*p.offset(pixel[13] as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(pixel[14] as isize) as i32) < c_b
                                                    {
                                                        if (*p.offset(pixel[15] as isize) as i32)
                                                            < c_b
                                                        {
                                                            current_block_218 = 2;
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else {
                                current_block_218 = 3;
                            }
                        } else {
                            current_block_218 = 3;
                        }
                    } else if (*p.offset(pixel[2] as isize) as i32) < c_b {
                        if *p.offset(pixel[9] as isize) as i32 > cb {
                            if *p.offset(pixel[10] as isize) as i32 > cb {
                                if *p.offset(pixel[11] as isize) as i32 > cb {
                                    if *p.offset(pixel[12] as isize) as i32 > cb {
                                        if *p.offset(pixel[13] as isize) as i32 > cb {
                                            if *p.offset(pixel[14] as isize) as i32 > cb {
                                                if *p.offset(pixel[15] as isize) as i32 > cb {
                                                    current_block_218 = 2;
                                                } else if *p.offset(pixel[6] as isize) as i32 > cb {
                                                    if *p.offset(pixel[7] as isize) as i32 > cb {
                                                        if *p.offset(pixel[8] as isize) as i32 > cb
                                                        {
                                                            current_block_218 = 2;
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else if *p.offset(pixel[5] as isize) as i32 > cb {
                                                if *p.offset(pixel[6] as isize) as i32 > cb {
                                                    if *p.offset(pixel[7] as isize) as i32 > cb {
                                                        if *p.offset(pixel[8] as isize) as i32 > cb
                                                        {
                                                            current_block_218 = 2;
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else if *p.offset(pixel[4] as isize) as i32 > cb {
                                            if *p.offset(pixel[5] as isize) as i32 > cb {
                                                if *p.offset(pixel[6] as isize) as i32 > cb {
                                                    if *p.offset(pixel[7] as isize) as i32 > cb {
                                                        if *p.offset(pixel[8] as isize) as i32 > cb
                                                        {
                                                            current_block_218 = 2;
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else if *p.offset(pixel[3] as isize) as i32 > cb {
                                        if *p.offset(pixel[4] as isize) as i32 > cb {
                                            if *p.offset(pixel[5] as isize) as i32 > cb {
                                                if *p.offset(pixel[6] as isize) as i32 > cb {
                                                    if *p.offset(pixel[7] as isize) as i32 > cb {
                                                        if *p.offset(pixel[8] as isize) as i32 > cb
                                                        {
                                                            current_block_218 = 2;
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else {
                                current_block_218 = 3;
                            }
                        } else if (*p.offset(pixel[9] as isize) as i32) < c_b {
                            if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                if (*p.offset(pixel[8] as isize) as i32) < c_b {
                                    if (*p.offset(pixel[10] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[5] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[4] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[3] as isize) as i32) < c_b {
                                                        current_block_218 = 2;
                                                    } else if (*p.offset(pixel[11] as isize) as i32)
                                                        < c_b
                                                    {
                                                        if (*p.offset(pixel[12] as isize) as i32)
                                                            < c_b
                                                        {
                                                            current_block_218 = 2;
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else if (*p.offset(pixel[11] as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(pixel[12] as isize) as i32) < c_b
                                                    {
                                                        if (*p.offset(pixel[13] as isize) as i32)
                                                            < c_b
                                                        {
                                                            current_block_218 = 2;
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else if (*p.offset(pixel[11] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[12] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[13] as isize) as i32) < c_b
                                                    {
                                                        if (*p.offset(pixel[14] as isize) as i32)
                                                            < c_b
                                                        {
                                                            current_block_218 = 2;
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else if (*p.offset(pixel[11] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[12] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[13] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[14] as isize) as i32) < c_b
                                                    {
                                                        if (*p.offset(pixel[15] as isize) as i32)
                                                            < c_b
                                                        {
                                                            current_block_218 = 2;
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else {
                                current_block_218 = 3;
                            }
                        } else {
                            current_block_218 = 3;
                        }
                    } else if *p.offset(pixel[9] as isize) as i32 > cb {
                        if *p.offset(pixel[10] as isize) as i32 > cb {
                            if *p.offset(pixel[11] as isize) as i32 > cb {
                                if *p.offset(pixel[12] as isize) as i32 > cb {
                                    if *p.offset(pixel[13] as isize) as i32 > cb {
                                        if *p.offset(pixel[14] as isize) as i32 > cb {
                                            if *p.offset(pixel[15] as isize) as i32 > cb {
                                                current_block_218 = 2;
                                            } else if *p.offset(pixel[6] as isize) as i32 > cb {
                                                if *p.offset(pixel[7] as isize) as i32 > cb {
                                                    if *p.offset(pixel[8] as isize) as i32 > cb {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else if *p.offset(pixel[5] as isize) as i32 > cb {
                                            if *p.offset(pixel[6] as isize) as i32 > cb {
                                                if *p.offset(pixel[7] as isize) as i32 > cb {
                                                    if *p.offset(pixel[8] as isize) as i32 > cb {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else if *p.offset(pixel[4] as isize) as i32 > cb {
                                        if *p.offset(pixel[5] as isize) as i32 > cb {
                                            if *p.offset(pixel[6] as isize) as i32 > cb {
                                                if *p.offset(pixel[7] as isize) as i32 > cb {
                                                    if *p.offset(pixel[8] as isize) as i32 > cb {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else if *p.offset(pixel[3] as isize) as i32 > cb {
                                    if *p.offset(pixel[4] as isize) as i32 > cb {
                                        if *p.offset(pixel[5] as isize) as i32 > cb {
                                            if *p.offset(pixel[6] as isize) as i32 > cb {
                                                if *p.offset(pixel[7] as isize) as i32 > cb {
                                                    if *p.offset(pixel[8] as isize) as i32 > cb {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else {
                                current_block_218 = 3;
                            }
                        } else {
                            current_block_218 = 3;
                        }
                    } else if (*p.offset(pixel[9] as isize) as i32) < c_b {
                        if (*p.offset(pixel[7] as isize) as i32) < c_b {
                            if (*p.offset(pixel[8] as isize) as i32) < c_b {
                                if (*p.offset(pixel[10] as isize) as i32) < c_b {
                                    if (*p.offset(pixel[11] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[5] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[4] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[3] as isize) as i32) < c_b {
                                                        current_block_218 = 2;
                                                    } else if (*p.offset(pixel[12] as isize) as i32)
                                                        < c_b
                                                    {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else if (*p.offset(pixel[12] as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(pixel[13] as isize) as i32) < c_b
                                                    {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else if (*p.offset(pixel[12] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[13] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[14] as isize) as i32) < c_b
                                                    {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else if (*p.offset(pixel[12] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[13] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[14] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[15] as isize) as i32) < c_b
                                                    {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else {
                                current_block_218 = 3;
                            }
                        } else {
                            current_block_218 = 3;
                        }
                    } else {
                        current_block_218 = 3;
                    }
                } else if (*p.offset(pixel[1] as isize) as i32) < c_b {
                    if *p.offset(pixel[8] as isize) as i32 > cb {
                        if *p.offset(pixel[9] as isize) as i32 > cb {
                            if *p.offset(pixel[10] as isize) as i32 > cb {
                                if *p.offset(pixel[11] as isize) as i32 > cb {
                                    if *p.offset(pixel[12] as isize) as i32 > cb {
                                        if *p.offset(pixel[13] as isize) as i32 > cb {
                                            if *p.offset(pixel[14] as isize) as i32 > cb {
                                                if *p.offset(pixel[15] as isize) as i32 > cb {
                                                    current_block_218 = 2;
                                                } else if *p.offset(pixel[6] as isize) as i32 > cb {
                                                    if *p.offset(pixel[7] as isize) as i32 > cb {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else if *p.offset(pixel[5] as isize) as i32 > cb {
                                                if *p.offset(pixel[6] as isize) as i32 > cb {
                                                    if *p.offset(pixel[7] as isize) as i32 > cb {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else if *p.offset(pixel[4] as isize) as i32 > cb {
                                            if *p.offset(pixel[5] as isize) as i32 > cb {
                                                if *p.offset(pixel[6] as isize) as i32 > cb {
                                                    if *p.offset(pixel[7] as isize) as i32 > cb {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else if *p.offset(pixel[3] as isize) as i32 > cb {
                                        if *p.offset(pixel[4] as isize) as i32 > cb {
                                            if *p.offset(pixel[5] as isize) as i32 > cb {
                                                if *p.offset(pixel[6] as isize) as i32 > cb {
                                                    if *p.offset(pixel[7] as isize) as i32 > cb {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else if *p.offset(pixel[2] as isize) as i32 > cb {
                                    if *p.offset(pixel[3] as isize) as i32 > cb {
                                        if *p.offset(pixel[4] as isize) as i32 > cb {
                                            if *p.offset(pixel[5] as isize) as i32 > cb {
                                                if *p.offset(pixel[6] as isize) as i32 > cb {
                                                    if *p.offset(pixel[7] as isize) as i32 > cb {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else {
                                current_block_218 = 3;
                            }
                        } else {
                            current_block_218 = 3;
                        }
                    } else if (*p.offset(pixel[8] as isize) as i32) < c_b {
                        if (*p.offset(pixel[7] as isize) as i32) < c_b {
                            if (*p.offset(pixel[9] as isize) as i32) < c_b {
                                if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                    if (*p.offset(pixel[5] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[4] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[3] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[2] as isize) as i32) < c_b {
                                                    current_block_218 = 2;
                                                } else if (*p.offset(pixel[10] as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(pixel[11] as isize) as i32) < c_b
                                                    {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else if (*p.offset(pixel[10] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[11] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[12] as isize) as i32) < c_b
                                                    {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else if (*p.offset(pixel[10] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[11] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[12] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[13] as isize) as i32) < c_b
                                                    {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else if (*p.offset(pixel[10] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[11] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[12] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[13] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[14] as isize) as i32) < c_b
                                                    {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else if (*p.offset(pixel[10] as isize) as i32) < c_b {
                                    if (*p.offset(pixel[11] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[12] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[13] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[14] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[15] as isize) as i32) < c_b
                                                    {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else {
                                current_block_218 = 3;
                            }
                        } else {
                            current_block_218 = 3;
                        }
                    } else {
                        current_block_218 = 3;
                    }
                } else if *p.offset(pixel[8] as isize) as i32 > cb {
                    if *p.offset(pixel[9] as isize) as i32 > cb {
                        if *p.offset(pixel[10] as isize) as i32 > cb {
                            if *p.offset(pixel[11] as isize) as i32 > cb {
                                if *p.offset(pixel[12] as isize) as i32 > cb {
                                    if *p.offset(pixel[13] as isize) as i32 > cb {
                                        if *p.offset(pixel[14] as isize) as i32 > cb {
                                            if *p.offset(pixel[15] as isize) as i32 > cb {
                                                current_block_218 = 2;
                                            } else if *p.offset(pixel[6] as isize) as i32 > cb {
                                                if *p.offset(pixel[7] as isize) as i32 > cb {
                                                    current_block_218 = 2;
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else if *p.offset(pixel[5] as isize) as i32 > cb {
                                            if *p.offset(pixel[6] as isize) as i32 > cb {
                                                if *p.offset(pixel[7] as isize) as i32 > cb {
                                                    current_block_218 = 2;
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else if *p.offset(pixel[4] as isize) as i32 > cb {
                                        if *p.offset(pixel[5] as isize) as i32 > cb {
                                            if *p.offset(pixel[6] as isize) as i32 > cb {
                                                if *p.offset(pixel[7] as isize) as i32 > cb {
                                                    current_block_218 = 2;
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else if *p.offset(pixel[3] as isize) as i32 > cb {
                                    if *p.offset(pixel[4] as isize) as i32 > cb {
                                        if *p.offset(pixel[5] as isize) as i32 > cb {
                                            if *p.offset(pixel[6] as isize) as i32 > cb {
                                                if *p.offset(pixel[7] as isize) as i32 > cb {
                                                    current_block_218 = 2;
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else if *p.offset(pixel[2] as isize) as i32 > cb {
                                if *p.offset(pixel[3] as isize) as i32 > cb {
                                    if *p.offset(pixel[4] as isize) as i32 > cb {
                                        if *p.offset(pixel[5] as isize) as i32 > cb {
                                            if *p.offset(pixel[6] as isize) as i32 > cb {
                                                if *p.offset(pixel[7] as isize) as i32 > cb {
                                                    current_block_218 = 2;
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else {
                                current_block_218 = 3;
                            }
                        } else {
                            current_block_218 = 3;
                        }
                    } else {
                        current_block_218 = 3;
                    }
                } else if (*p.offset(pixel[8] as isize) as i32) < c_b {
                    if (*p.offset(pixel[7] as isize) as i32) < c_b {
                        if (*p.offset(pixel[9] as isize) as i32) < c_b {
                            if (*p.offset(pixel[10] as isize) as i32) < c_b {
                                if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                    if (*p.offset(pixel[5] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[4] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[3] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[2] as isize) as i32) < c_b {
                                                    current_block_218 = 2;
                                                } else if (*p.offset(pixel[11] as isize) as i32)
                                                    < c_b
                                                {
                                                    current_block_218 = 2;
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else if (*p.offset(pixel[11] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[12] as isize) as i32) < c_b {
                                                    current_block_218 = 2;
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else if (*p.offset(pixel[11] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[12] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[13] as isize) as i32) < c_b {
                                                    current_block_218 = 2;
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else if (*p.offset(pixel[11] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[12] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[13] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[14] as isize) as i32) < c_b {
                                                    current_block_218 = 2;
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else if (*p.offset(pixel[11] as isize) as i32) < c_b {
                                    if (*p.offset(pixel[12] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[13] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[14] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[15] as isize) as i32) < c_b {
                                                    current_block_218 = 2;
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else {
                                current_block_218 = 3;
                            }
                        } else {
                            current_block_218 = 3;
                        }
                    } else {
                        current_block_218 = 3;
                    }
                } else {
                    current_block_218 = 3;
                }
            } else if (*p.offset(pixel[0] as isize) as i32) < c_b {
                if *p.offset(pixel[1] as isize) as i32 > cb {
                    if *p.offset(pixel[8] as isize) as i32 > cb {
                        if *p.offset(pixel[7] as isize) as i32 > cb {
                            if *p.offset(pixel[9] as isize) as i32 > cb {
                                if *p.offset(pixel[6] as isize) as i32 > cb {
                                    if *p.offset(pixel[5] as isize) as i32 > cb {
                                        if *p.offset(pixel[4] as isize) as i32 > cb {
                                            if *p.offset(pixel[3] as isize) as i32 > cb {
                                                if *p.offset(pixel[2] as isize) as i32 > cb {
                                                    current_block_218 = 2;
                                                } else if *p.offset(pixel[10] as isize) as i32 > cb
                                                {
                                                    if *p.offset(pixel[11] as isize) as i32 > cb {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else if *p.offset(pixel[10] as isize) as i32 > cb {
                                                if *p.offset(pixel[11] as isize) as i32 > cb {
                                                    if *p.offset(pixel[12] as isize) as i32 > cb {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else if *p.offset(pixel[10] as isize) as i32 > cb {
                                            if *p.offset(pixel[11] as isize) as i32 > cb {
                                                if *p.offset(pixel[12] as isize) as i32 > cb {
                                                    if *p.offset(pixel[13] as isize) as i32 > cb {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else if *p.offset(pixel[10] as isize) as i32 > cb {
                                        if *p.offset(pixel[11] as isize) as i32 > cb {
                                            if *p.offset(pixel[12] as isize) as i32 > cb {
                                                if *p.offset(pixel[13] as isize) as i32 > cb {
                                                    if *p.offset(pixel[14] as isize) as i32 > cb {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else if *p.offset(pixel[10] as isize) as i32 > cb {
                                    if *p.offset(pixel[11] as isize) as i32 > cb {
                                        if *p.offset(pixel[12] as isize) as i32 > cb {
                                            if *p.offset(pixel[13] as isize) as i32 > cb {
                                                if *p.offset(pixel[14] as isize) as i32 > cb {
                                                    if *p.offset(pixel[15] as isize) as i32 > cb {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else {
                                current_block_218 = 3;
                            }
                        } else {
                            current_block_218 = 3;
                        }
                    } else if (*p.offset(pixel[8] as isize) as i32) < c_b {
                        if (*p.offset(pixel[9] as isize) as i32) < c_b {
                            if (*p.offset(pixel[10] as isize) as i32) < c_b {
                                if (*p.offset(pixel[11] as isize) as i32) < c_b {
                                    if (*p.offset(pixel[12] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[13] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[14] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[15] as isize) as i32) < c_b {
                                                    current_block_218 = 2;
                                                } else if (*p.offset(pixel[6] as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else if (*p.offset(pixel[5] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else if (*p.offset(pixel[4] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[5] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else if (*p.offset(pixel[3] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[4] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[5] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else if (*p.offset(pixel[2] as isize) as i32) < c_b {
                                    if (*p.offset(pixel[3] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[4] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[5] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else {
                                current_block_218 = 3;
                            }
                        } else {
                            current_block_218 = 3;
                        }
                    } else {
                        current_block_218 = 3;
                    }
                } else if (*p.offset(pixel[1] as isize) as i32) < c_b {
                    if *p.offset(pixel[2] as isize) as i32 > cb {
                        if *p.offset(pixel[9] as isize) as i32 > cb {
                            if *p.offset(pixel[7] as isize) as i32 > cb {
                                if *p.offset(pixel[8] as isize) as i32 > cb {
                                    if *p.offset(pixel[10] as isize) as i32 > cb {
                                        if *p.offset(pixel[6] as isize) as i32 > cb {
                                            if *p.offset(pixel[5] as isize) as i32 > cb {
                                                if *p.offset(pixel[4] as isize) as i32 > cb {
                                                    if *p.offset(pixel[3] as isize) as i32 > cb {
                                                        current_block_218 = 2;
                                                    } else if *p.offset(pixel[11] as isize) as i32
                                                        > cb
                                                    {
                                                        if *p.offset(pixel[12] as isize) as i32 > cb
                                                        {
                                                            current_block_218 = 2;
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else if *p.offset(pixel[11] as isize) as i32 > cb
                                                {
                                                    if *p.offset(pixel[12] as isize) as i32 > cb {
                                                        if *p.offset(pixel[13] as isize) as i32 > cb
                                                        {
                                                            current_block_218 = 2;
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else if *p.offset(pixel[11] as isize) as i32 > cb {
                                                if *p.offset(pixel[12] as isize) as i32 > cb {
                                                    if *p.offset(pixel[13] as isize) as i32 > cb {
                                                        if *p.offset(pixel[14] as isize) as i32 > cb
                                                        {
                                                            current_block_218 = 2;
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else if *p.offset(pixel[11] as isize) as i32 > cb {
                                            if *p.offset(pixel[12] as isize) as i32 > cb {
                                                if *p.offset(pixel[13] as isize) as i32 > cb {
                                                    if *p.offset(pixel[14] as isize) as i32 > cb {
                                                        if *p.offset(pixel[15] as isize) as i32 > cb
                                                        {
                                                            current_block_218 = 2;
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else {
                                current_block_218 = 3;
                            }
                        } else if (*p.offset(pixel[9] as isize) as i32) < c_b {
                            if (*p.offset(pixel[10] as isize) as i32) < c_b {
                                if (*p.offset(pixel[11] as isize) as i32) < c_b {
                                    if (*p.offset(pixel[12] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[13] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[14] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[15] as isize) as i32) < c_b {
                                                    current_block_218 = 2;
                                                } else if (*p.offset(pixel[6] as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                                        if (*p.offset(pixel[8] as isize) as i32)
                                                            < c_b
                                                        {
                                                            current_block_218 = 2;
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else if (*p.offset(pixel[5] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                                        if (*p.offset(pixel[8] as isize) as i32)
                                                            < c_b
                                                        {
                                                            current_block_218 = 2;
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else if (*p.offset(pixel[4] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[5] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                                        if (*p.offset(pixel[8] as isize) as i32)
                                                            < c_b
                                                        {
                                                            current_block_218 = 2;
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else if (*p.offset(pixel[3] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[4] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[5] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                                        if (*p.offset(pixel[8] as isize) as i32)
                                                            < c_b
                                                        {
                                                            current_block_218 = 2;
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else {
                                current_block_218 = 3;
                            }
                        } else {
                            current_block_218 = 3;
                        }
                    } else if (*p.offset(pixel[2] as isize) as i32) < c_b {
                        if *p.offset(pixel[3] as isize) as i32 > cb {
                            if *p.offset(pixel[10] as isize) as i32 > cb {
                                if *p.offset(pixel[7] as isize) as i32 > cb {
                                    if *p.offset(pixel[8] as isize) as i32 > cb {
                                        if *p.offset(pixel[9] as isize) as i32 > cb {
                                            if *p.offset(pixel[11] as isize) as i32 > cb {
                                                if *p.offset(pixel[6] as isize) as i32 > cb {
                                                    if *p.offset(pixel[5] as isize) as i32 > cb {
                                                        if *p.offset(pixel[4] as isize) as i32 > cb
                                                        {
                                                            current_block_218 = 2;
                                                        } else if *p.offset(pixel[12] as isize)
                                                            as i32
                                                            > cb
                                                        {
                                                            if *p.offset(pixel[13] as isize) as i32
                                                                > cb
                                                            {
                                                                current_block_218 = 2;
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else if *p.offset(pixel[12] as isize) as i32
                                                        > cb
                                                    {
                                                        if *p.offset(pixel[13] as isize) as i32 > cb
                                                        {
                                                            if *p.offset(pixel[14] as isize) as i32
                                                                > cb
                                                            {
                                                                current_block_218 = 2;
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else if *p.offset(pixel[12] as isize) as i32 > cb
                                                {
                                                    if *p.offset(pixel[13] as isize) as i32 > cb {
                                                        if *p.offset(pixel[14] as isize) as i32 > cb
                                                        {
                                                            if *p.offset(pixel[15] as isize) as i32
                                                                > cb
                                                            {
                                                                current_block_218 = 2;
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else if (*p.offset(pixel[10] as isize) as i32) < c_b {
                                if (*p.offset(pixel[11] as isize) as i32) < c_b {
                                    if (*p.offset(pixel[12] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[13] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[14] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[15] as isize) as i32) < c_b {
                                                    current_block_218 = 2;
                                                } else if (*p.offset(pixel[6] as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                                        if (*p.offset(pixel[8] as isize) as i32)
                                                            < c_b
                                                        {
                                                            if (*p.offset(pixel[9] as isize) as i32)
                                                                < c_b
                                                            {
                                                                current_block_218 = 2;
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else if (*p.offset(pixel[5] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                                        if (*p.offset(pixel[8] as isize) as i32)
                                                            < c_b
                                                        {
                                                            if (*p.offset(pixel[9] as isize) as i32)
                                                                < c_b
                                                            {
                                                                current_block_218 = 2;
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else if (*p.offset(pixel[4] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[5] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                                        if (*p.offset(pixel[8] as isize) as i32)
                                                            < c_b
                                                        {
                                                            if (*p.offset(pixel[9] as isize) as i32)
                                                                < c_b
                                                            {
                                                                current_block_218 = 2;
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else {
                                current_block_218 = 3;
                            }
                        } else if (*p.offset(pixel[3] as isize) as i32) < c_b {
                            if *p.offset(pixel[4] as isize) as i32 > cb {
                                if *p.offset(pixel[13] as isize) as i32 > cb {
                                    if *p.offset(pixel[7] as isize) as i32 > cb {
                                        if *p.offset(pixel[8] as isize) as i32 > cb {
                                            if *p.offset(pixel[9] as isize) as i32 > cb {
                                                if *p.offset(pixel[10] as isize) as i32 > cb {
                                                    if *p.offset(pixel[11] as isize) as i32 > cb {
                                                        if *p.offset(pixel[12] as isize) as i32 > cb
                                                        {
                                                            if *p.offset(pixel[6] as isize) as i32
                                                                > cb
                                                            {
                                                                if *p.offset(pixel[5] as isize)
                                                                    as i32
                                                                    > cb
                                                                {
                                                                    current_block_218 = 2;
                                                                } else if *p
                                                                    .offset(pixel[14] as isize)
                                                                    as i32
                                                                    > cb
                                                                {
                                                                    current_block_218 = 2;
                                                                } else {
                                                                    current_block_218 = 3;
                                                                }
                                                            } else if *p.offset(pixel[14] as isize)
                                                                as i32
                                                                > cb
                                                            {
                                                                if *p.offset(pixel[15] as isize)
                                                                    as i32
                                                                    > cb
                                                                {
                                                                    current_block_218 = 2;
                                                                } else {
                                                                    current_block_218 = 3;
                                                                }
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else if (*p.offset(pixel[13] as isize) as i32) < c_b {
                                    if *p.offset(pixel[11] as isize) as i32 > cb {
                                        if *p.offset(pixel[5] as isize) as i32 > cb {
                                            if *p.offset(pixel[6] as isize) as i32 > cb {
                                                if *p.offset(pixel[7] as isize) as i32 > cb {
                                                    if *p.offset(pixel[8] as isize) as i32 > cb {
                                                        if *p.offset(pixel[9] as isize) as i32 > cb
                                                        {
                                                            if *p.offset(pixel[10] as isize) as i32
                                                                > cb
                                                            {
                                                                if *p.offset(pixel[12] as isize)
                                                                    as i32
                                                                    > cb
                                                                {
                                                                    current_block_218 = 2;
                                                                } else {
                                                                    current_block_218 = 3;
                                                                }
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else if (*p.offset(pixel[11] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[12] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[14] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[15] as isize) as i32) < c_b {
                                                    current_block_218 = 2;
                                                } else if (*p.offset(pixel[6] as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                                        if (*p.offset(pixel[8] as isize) as i32)
                                                            < c_b
                                                        {
                                                            if (*p.offset(pixel[9] as isize) as i32)
                                                                < c_b
                                                            {
                                                                if (*p.offset(pixel[10] as isize)
                                                                    as i32)
                                                                    < c_b
                                                                {
                                                                    current_block_218 = 2;
                                                                } else {
                                                                    current_block_218 = 3;
                                                                }
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else if (*p.offset(pixel[5] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                                        if (*p.offset(pixel[8] as isize) as i32)
                                                            < c_b
                                                        {
                                                            if (*p.offset(pixel[9] as isize) as i32)
                                                                < c_b
                                                            {
                                                                if (*p.offset(pixel[10] as isize)
                                                                    as i32)
                                                                    < c_b
                                                                {
                                                                    current_block_218 = 2;
                                                                } else {
                                                                    current_block_218 = 3;
                                                                }
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else if *p.offset(pixel[5] as isize) as i32 > cb {
                                    if *p.offset(pixel[6] as isize) as i32 > cb {
                                        if *p.offset(pixel[7] as isize) as i32 > cb {
                                            if *p.offset(pixel[8] as isize) as i32 > cb {
                                                if *p.offset(pixel[9] as isize) as i32 > cb {
                                                    if *p.offset(pixel[10] as isize) as i32 > cb {
                                                        if *p.offset(pixel[11] as isize) as i32 > cb
                                                        {
                                                            if *p.offset(pixel[12] as isize) as i32
                                                                > cb
                                                            {
                                                                current_block_218 = 2;
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else if (*p.offset(pixel[4] as isize) as i32) < c_b {
                                if *p.offset(pixel[5] as isize) as i32 > cb {
                                    if *p.offset(pixel[14] as isize) as i32 > cb {
                                        if *p.offset(pixel[7] as isize) as i32 > cb {
                                            if *p.offset(pixel[8] as isize) as i32 > cb {
                                                if *p.offset(pixel[9] as isize) as i32 > cb {
                                                    if *p.offset(pixel[10] as isize) as i32 > cb {
                                                        if *p.offset(pixel[11] as isize) as i32 > cb
                                                        {
                                                            if *p.offset(pixel[12] as isize) as i32
                                                                > cb
                                                            {
                                                                if *p.offset(pixel[13] as isize)
                                                                    as i32
                                                                    > cb
                                                                {
                                                                    if *p.offset(pixel[6] as isize)
                                                                        as i32
                                                                        > cb
                                                                    {
                                                                        current_block_218 = 2;
                                                                    } else if *p
                                                                        .offset(pixel[15] as isize)
                                                                        as i32
                                                                        > cb
                                                                    {
                                                                        current_block_218 = 2;
                                                                    } else {
                                                                        current_block_218 = 3;
                                                                    }
                                                                } else {
                                                                    current_block_218 = 3;
                                                                }
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else if (*p.offset(pixel[14] as isize) as i32) < c_b {
                                        if *p.offset(pixel[12] as isize) as i32 > cb {
                                            if *p.offset(pixel[6] as isize) as i32 > cb {
                                                if *p.offset(pixel[7] as isize) as i32 > cb {
                                                    if *p.offset(pixel[8] as isize) as i32 > cb {
                                                        if *p.offset(pixel[9] as isize) as i32 > cb
                                                        {
                                                            if *p.offset(pixel[10] as isize) as i32
                                                                > cb
                                                            {
                                                                if *p.offset(pixel[11] as isize)
                                                                    as i32
                                                                    > cb
                                                                {
                                                                    if *p.offset(pixel[13] as isize)
                                                                        as i32
                                                                        > cb
                                                                    {
                                                                        current_block_218 = 2;
                                                                    } else {
                                                                        current_block_218 = 3;
                                                                    }
                                                                } else {
                                                                    current_block_218 = 3;
                                                                }
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else if (*p.offset(pixel[12] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[13] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[15] as isize) as i32) < c_b {
                                                    current_block_218 = 2;
                                                } else if (*p.offset(pixel[6] as isize) as i32)
                                                    < c_b
                                                {
                                                    if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                                        if (*p.offset(pixel[8] as isize) as i32)
                                                            < c_b
                                                        {
                                                            if (*p.offset(pixel[9] as isize) as i32)
                                                                < c_b
                                                            {
                                                                if (*p.offset(pixel[10] as isize)
                                                                    as i32)
                                                                    < c_b
                                                                {
                                                                    if (*p
                                                                        .offset(pixel[11] as isize)
                                                                        as i32)
                                                                        < c_b
                                                                    {
                                                                        current_block_218 = 2;
                                                                    } else {
                                                                        current_block_218 = 3;
                                                                    }
                                                                } else {
                                                                    current_block_218 = 3;
                                                                }
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else if *p.offset(pixel[6] as isize) as i32 > cb {
                                        if *p.offset(pixel[7] as isize) as i32 > cb {
                                            if *p.offset(pixel[8] as isize) as i32 > cb {
                                                if *p.offset(pixel[9] as isize) as i32 > cb {
                                                    if *p.offset(pixel[10] as isize) as i32 > cb {
                                                        if *p.offset(pixel[11] as isize) as i32 > cb
                                                        {
                                                            if *p.offset(pixel[12] as isize) as i32
                                                                > cb
                                                            {
                                                                if *p.offset(pixel[13] as isize)
                                                                    as i32
                                                                    > cb
                                                                {
                                                                    current_block_218 = 2;
                                                                } else {
                                                                    current_block_218 = 3;
                                                                }
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else if (*p.offset(pixel[5] as isize) as i32) < c_b {
                                    if *p.offset(pixel[6] as isize) as i32 > cb {
                                        if (*p.offset(pixel[15] as isize) as i32) < c_b {
                                            if *p.offset(pixel[13] as isize) as i32 > cb {
                                                if *p.offset(pixel[7] as isize) as i32 > cb {
                                                    if *p.offset(pixel[8] as isize) as i32 > cb {
                                                        if *p.offset(pixel[9] as isize) as i32 > cb
                                                        {
                                                            if *p.offset(pixel[10] as isize) as i32
                                                                > cb
                                                            {
                                                                if *p.offset(pixel[11] as isize)
                                                                    as i32
                                                                    > cb
                                                                {
                                                                    if *p.offset(pixel[12] as isize)
                                                                        as i32
                                                                        > cb
                                                                    {
                                                                        if *p.offset(
                                                                            pixel[14] as isize,
                                                                        )
                                                                            as i32
                                                                            > cb
                                                                        {
                                                                            current_block_218 = 2;
                                                                        } else {
                                                                            current_block_218 = 3;
                                                                        }
                                                                    } else {
                                                                        current_block_218 = 3;
                                                                    }
                                                                } else {
                                                                    current_block_218 = 3;
                                                                }
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else if (*p.offset(pixel[13] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[14] as isize) as i32) < c_b {
                                                    current_block_218 = 2;
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else if *p.offset(pixel[7] as isize) as i32 > cb {
                                            if *p.offset(pixel[8] as isize) as i32 > cb {
                                                if *p.offset(pixel[9] as isize) as i32 > cb {
                                                    if *p.offset(pixel[10] as isize) as i32 > cb {
                                                        if *p.offset(pixel[11] as isize) as i32 > cb
                                                        {
                                                            if *p.offset(pixel[12] as isize) as i32
                                                                > cb
                                                            {
                                                                if *p.offset(pixel[13] as isize)
                                                                    as i32
                                                                    > cb
                                                                {
                                                                    if *p.offset(pixel[14] as isize)
                                                                        as i32
                                                                        > cb
                                                                    {
                                                                        current_block_218 = 2;
                                                                    } else {
                                                                        current_block_218 = 3;
                                                                    }
                                                                } else {
                                                                    current_block_218 = 3;
                                                                }
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                        if *p.offset(pixel[7] as isize) as i32 > cb {
                                            if *p.offset(pixel[14] as isize) as i32 > cb {
                                                if *p.offset(pixel[8] as isize) as i32 > cb {
                                                    if *p.offset(pixel[9] as isize) as i32 > cb {
                                                        if *p.offset(pixel[10] as isize) as i32 > cb
                                                        {
                                                            if *p.offset(pixel[11] as isize) as i32
                                                                > cb
                                                            {
                                                                if *p.offset(pixel[12] as isize)
                                                                    as i32
                                                                    > cb
                                                                {
                                                                    if *p.offset(pixel[13] as isize)
                                                                        as i32
                                                                        > cb
                                                                    {
                                                                        if *p.offset(
                                                                            pixel[15] as isize,
                                                                        )
                                                                            as i32
                                                                            > cb
                                                                        {
                                                                            current_block_218 = 2;
                                                                        } else {
                                                                            current_block_218 = 3;
                                                                        }
                                                                    } else {
                                                                        current_block_218 = 3;
                                                                    }
                                                                } else {
                                                                    current_block_218 = 3;
                                                                }
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else if (*p.offset(pixel[14] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[15] as isize) as i32) < c_b {
                                                    current_block_218 = 2;
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[8] as isize) as i32) < c_b {
                                                current_block_218 = 2;
                                            } else if (*p.offset(pixel[15] as isize) as i32) < c_b {
                                                current_block_218 = 2;
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else if (*p.offset(pixel[14] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[15] as isize) as i32) < c_b {
                                                current_block_218 = 2;
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else if *p.offset(pixel[13] as isize) as i32 > cb {
                                        if *p.offset(pixel[7] as isize) as i32 > cb {
                                            if *p.offset(pixel[8] as isize) as i32 > cb {
                                                if *p.offset(pixel[9] as isize) as i32 > cb {
                                                    if *p.offset(pixel[10] as isize) as i32 > cb {
                                                        if *p.offset(pixel[11] as isize) as i32 > cb
                                                        {
                                                            if *p.offset(pixel[12] as isize) as i32
                                                                > cb
                                                            {
                                                                if *p.offset(pixel[14] as isize)
                                                                    as i32
                                                                    > cb
                                                                {
                                                                    if *p.offset(pixel[15] as isize)
                                                                        as i32
                                                                        > cb
                                                                    {
                                                                        current_block_218 = 2;
                                                                    } else {
                                                                        current_block_218 = 3;
                                                                    }
                                                                } else {
                                                                    current_block_218 = 3;
                                                                }
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else if (*p.offset(pixel[13] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[14] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[15] as isize) as i32) < c_b {
                                                current_block_218 = 2;
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else if *p.offset(pixel[12] as isize) as i32 > cb {
                                    if *p.offset(pixel[7] as isize) as i32 > cb {
                                        if *p.offset(pixel[8] as isize) as i32 > cb {
                                            if *p.offset(pixel[9] as isize) as i32 > cb {
                                                if *p.offset(pixel[10] as isize) as i32 > cb {
                                                    if *p.offset(pixel[11] as isize) as i32 > cb {
                                                        if *p.offset(pixel[13] as isize) as i32 > cb
                                                        {
                                                            if *p.offset(pixel[14] as isize) as i32
                                                                > cb
                                                            {
                                                                if *p.offset(pixel[6] as isize)
                                                                    as i32
                                                                    > cb
                                                                {
                                                                    current_block_218 = 2;
                                                                } else if *p
                                                                    .offset(pixel[15] as isize)
                                                                    as i32
                                                                    > cb
                                                                {
                                                                    current_block_218 = 2;
                                                                } else {
                                                                    current_block_218 = 3;
                                                                }
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else if (*p.offset(pixel[12] as isize) as i32) < c_b {
                                    if (*p.offset(pixel[13] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[14] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[15] as isize) as i32) < c_b {
                                                current_block_218 = 2;
                                            } else if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[8] as isize) as i32) < c_b {
                                                        if (*p.offset(pixel[9] as isize) as i32)
                                                            < c_b
                                                        {
                                                            if (*p.offset(pixel[10] as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                if (*p.offset(pixel[11] as isize)
                                                                    as i32)
                                                                    < c_b
                                                                {
                                                                    current_block_218 = 2;
                                                                } else {
                                                                    current_block_218 = 3;
                                                                }
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else if *p.offset(pixel[11] as isize) as i32 > cb {
                                if *p.offset(pixel[7] as isize) as i32 > cb {
                                    if *p.offset(pixel[8] as isize) as i32 > cb {
                                        if *p.offset(pixel[9] as isize) as i32 > cb {
                                            if *p.offset(pixel[10] as isize) as i32 > cb {
                                                if *p.offset(pixel[12] as isize) as i32 > cb {
                                                    if *p.offset(pixel[13] as isize) as i32 > cb {
                                                        if *p.offset(pixel[6] as isize) as i32 > cb
                                                        {
                                                            if *p.offset(pixel[5] as isize) as i32
                                                                > cb
                                                            {
                                                                current_block_218 = 2;
                                                            } else if *p.offset(pixel[14] as isize)
                                                                as i32
                                                                > cb
                                                            {
                                                                current_block_218 = 2;
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else if *p.offset(pixel[14] as isize)
                                                            as i32
                                                            > cb
                                                        {
                                                            if *p.offset(pixel[15] as isize) as i32
                                                                > cb
                                                            {
                                                                current_block_218 = 2;
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else if (*p.offset(pixel[11] as isize) as i32) < c_b {
                                if (*p.offset(pixel[12] as isize) as i32) < c_b {
                                    if (*p.offset(pixel[13] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[14] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[15] as isize) as i32) < c_b {
                                                current_block_218 = 2;
                                            } else if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[8] as isize) as i32) < c_b {
                                                        if (*p.offset(pixel[9] as isize) as i32)
                                                            < c_b
                                                        {
                                                            if (*p.offset(pixel[10] as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                current_block_218 = 2;
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else if (*p.offset(pixel[5] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[8] as isize) as i32) < c_b {
                                                        if (*p.offset(pixel[9] as isize) as i32)
                                                            < c_b
                                                        {
                                                            if (*p.offset(pixel[10] as isize)
                                                                as i32)
                                                                < c_b
                                                            {
                                                                current_block_218 = 2;
                                                            } else {
                                                                current_block_218 = 3;
                                                            }
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else {
                                current_block_218 = 3;
                            }
                        } else if *p.offset(pixel[10] as isize) as i32 > cb {
                            if *p.offset(pixel[7] as isize) as i32 > cb {
                                if *p.offset(pixel[8] as isize) as i32 > cb {
                                    if *p.offset(pixel[9] as isize) as i32 > cb {
                                        if *p.offset(pixel[11] as isize) as i32 > cb {
                                            if *p.offset(pixel[12] as isize) as i32 > cb {
                                                if *p.offset(pixel[6] as isize) as i32 > cb {
                                                    if *p.offset(pixel[5] as isize) as i32 > cb {
                                                        if *p.offset(pixel[4] as isize) as i32 > cb
                                                        {
                                                            current_block_218 = 2;
                                                        } else if *p.offset(pixel[13] as isize)
                                                            as i32
                                                            > cb
                                                        {
                                                            current_block_218 = 2;
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else if *p.offset(pixel[13] as isize) as i32
                                                        > cb
                                                    {
                                                        if *p.offset(pixel[14] as isize) as i32 > cb
                                                        {
                                                            current_block_218 = 2;
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else if *p.offset(pixel[13] as isize) as i32 > cb
                                                {
                                                    if *p.offset(pixel[14] as isize) as i32 > cb {
                                                        if *p.offset(pixel[15] as isize) as i32 > cb
                                                        {
                                                            current_block_218 = 2;
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else {
                                current_block_218 = 3;
                            }
                        } else if (*p.offset(pixel[10] as isize) as i32) < c_b {
                            if (*p.offset(pixel[11] as isize) as i32) < c_b {
                                if (*p.offset(pixel[12] as isize) as i32) < c_b {
                                    if (*p.offset(pixel[13] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[14] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[15] as isize) as i32) < c_b {
                                                current_block_218 = 2;
                                            } else if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[8] as isize) as i32) < c_b {
                                                        if (*p.offset(pixel[9] as isize) as i32)
                                                            < c_b
                                                        {
                                                            current_block_218 = 2;
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else if (*p.offset(pixel[5] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[8] as isize) as i32) < c_b {
                                                        if (*p.offset(pixel[9] as isize) as i32)
                                                            < c_b
                                                        {
                                                            current_block_218 = 2;
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else if (*p.offset(pixel[4] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[5] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[8] as isize) as i32) < c_b {
                                                        if (*p.offset(pixel[9] as isize) as i32)
                                                            < c_b
                                                        {
                                                            current_block_218 = 2;
                                                        } else {
                                                            current_block_218 = 3;
                                                        }
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else {
                                current_block_218 = 3;
                            }
                        } else {
                            current_block_218 = 3;
                        }
                    } else if *p.offset(pixel[9] as isize) as i32 > cb {
                        if *p.offset(pixel[7] as isize) as i32 > cb {
                            if *p.offset(pixel[8] as isize) as i32 > cb {
                                if *p.offset(pixel[10] as isize) as i32 > cb {
                                    if *p.offset(pixel[11] as isize) as i32 > cb {
                                        if *p.offset(pixel[6] as isize) as i32 > cb {
                                            if *p.offset(pixel[5] as isize) as i32 > cb {
                                                if *p.offset(pixel[4] as isize) as i32 > cb {
                                                    if *p.offset(pixel[3] as isize) as i32 > cb {
                                                        current_block_218 = 2;
                                                    } else if *p.offset(pixel[12] as isize) as i32
                                                        > cb
                                                    {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else if *p.offset(pixel[12] as isize) as i32 > cb
                                                {
                                                    if *p.offset(pixel[13] as isize) as i32 > cb {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else if *p.offset(pixel[12] as isize) as i32 > cb {
                                                if *p.offset(pixel[13] as isize) as i32 > cb {
                                                    if *p.offset(pixel[14] as isize) as i32 > cb {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else if *p.offset(pixel[12] as isize) as i32 > cb {
                                            if *p.offset(pixel[13] as isize) as i32 > cb {
                                                if *p.offset(pixel[14] as isize) as i32 > cb {
                                                    if *p.offset(pixel[15] as isize) as i32 > cb {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else {
                                current_block_218 = 3;
                            }
                        } else {
                            current_block_218 = 3;
                        }
                    } else if (*p.offset(pixel[9] as isize) as i32) < c_b {
                        if (*p.offset(pixel[10] as isize) as i32) < c_b {
                            if (*p.offset(pixel[11] as isize) as i32) < c_b {
                                if (*p.offset(pixel[12] as isize) as i32) < c_b {
                                    if (*p.offset(pixel[13] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[14] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[15] as isize) as i32) < c_b {
                                                current_block_218 = 2;
                                            } else if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[8] as isize) as i32) < c_b {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else if (*p.offset(pixel[5] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[8] as isize) as i32) < c_b {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else if (*p.offset(pixel[4] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[5] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[8] as isize) as i32) < c_b {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else if (*p.offset(pixel[3] as isize) as i32) < c_b {
                                    if (*p.offset(pixel[4] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[5] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                                    if (*p.offset(pixel[8] as isize) as i32) < c_b {
                                                        current_block_218 = 2;
                                                    } else {
                                                        current_block_218 = 3;
                                                    }
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else {
                                current_block_218 = 3;
                            }
                        } else {
                            current_block_218 = 3;
                        }
                    } else {
                        current_block_218 = 3;
                    }
                } else if *p.offset(pixel[8] as isize) as i32 > cb {
                    if *p.offset(pixel[7] as isize) as i32 > cb {
                        if *p.offset(pixel[9] as isize) as i32 > cb {
                            if *p.offset(pixel[10] as isize) as i32 > cb {
                                if *p.offset(pixel[6] as isize) as i32 > cb {
                                    if *p.offset(pixel[5] as isize) as i32 > cb {
                                        if *p.offset(pixel[4] as isize) as i32 > cb {
                                            if *p.offset(pixel[3] as isize) as i32 > cb {
                                                if *p.offset(pixel[2] as isize) as i32 > cb {
                                                    current_block_218 = 2;
                                                } else if *p.offset(pixel[11] as isize) as i32 > cb
                                                {
                                                    current_block_218 = 2;
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else if *p.offset(pixel[11] as isize) as i32 > cb {
                                                if *p.offset(pixel[12] as isize) as i32 > cb {
                                                    current_block_218 = 2;
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else if *p.offset(pixel[11] as isize) as i32 > cb {
                                            if *p.offset(pixel[12] as isize) as i32 > cb {
                                                if *p.offset(pixel[13] as isize) as i32 > cb {
                                                    current_block_218 = 2;
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else if *p.offset(pixel[11] as isize) as i32 > cb {
                                        if *p.offset(pixel[12] as isize) as i32 > cb {
                                            if *p.offset(pixel[13] as isize) as i32 > cb {
                                                if *p.offset(pixel[14] as isize) as i32 > cb {
                                                    current_block_218 = 2;
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else if *p.offset(pixel[11] as isize) as i32 > cb {
                                    if *p.offset(pixel[12] as isize) as i32 > cb {
                                        if *p.offset(pixel[13] as isize) as i32 > cb {
                                            if *p.offset(pixel[14] as isize) as i32 > cb {
                                                if *p.offset(pixel[15] as isize) as i32 > cb {
                                                    current_block_218 = 2;
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else {
                                current_block_218 = 3;
                            }
                        } else {
                            current_block_218 = 3;
                        }
                    } else {
                        current_block_218 = 3;
                    }
                } else if (*p.offset(pixel[8] as isize) as i32) < c_b {
                    if (*p.offset(pixel[9] as isize) as i32) < c_b {
                        if (*p.offset(pixel[10] as isize) as i32) < c_b {
                            if (*p.offset(pixel[11] as isize) as i32) < c_b {
                                if (*p.offset(pixel[12] as isize) as i32) < c_b {
                                    if (*p.offset(pixel[13] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[14] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[15] as isize) as i32) < c_b {
                                                current_block_218 = 2;
                                            } else if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                                    current_block_218 = 2;
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else if (*p.offset(pixel[5] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                                    current_block_218 = 2;
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else if (*p.offset(pixel[4] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[5] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                                    current_block_218 = 2;
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else if (*p.offset(pixel[3] as isize) as i32) < c_b {
                                    if (*p.offset(pixel[4] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[5] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                                    current_block_218 = 2;
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else if (*p.offset(pixel[2] as isize) as i32) < c_b {
                                if (*p.offset(pixel[3] as isize) as i32) < c_b {
                                    if (*p.offset(pixel[4] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[5] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[6] as isize) as i32) < c_b {
                                                if (*p.offset(pixel[7] as isize) as i32) < c_b {
                                                    current_block_218 = 2;
                                                } else {
                                                    current_block_218 = 3;
                                                }
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else {
                                current_block_218 = 3;
                            }
                        } else {
                            current_block_218 = 3;
                        }
                    } else {
                        current_block_218 = 3;
                    }
                } else {
                    current_block_218 = 3;
                }
            } else if *p.offset(pixel[7] as isize) as i32 > cb {
                if *p.offset(pixel[8] as isize) as i32 > cb {
                    if *p.offset(pixel[9] as isize) as i32 > cb {
                        if *p.offset(pixel[6] as isize) as i32 > cb {
                            if *p.offset(pixel[5] as isize) as i32 > cb {
                                if *p.offset(pixel[4] as isize) as i32 > cb {
                                    if *p.offset(pixel[3] as isize) as i32 > cb {
                                        if *p.offset(pixel[2] as isize) as i32 > cb {
                                            if *p.offset(pixel[1] as isize) as i32 > cb {
                                                current_block_218 = 2;
                                            } else if *p.offset(pixel[10] as isize) as i32 > cb {
                                                current_block_218 = 2;
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else if *p.offset(pixel[10] as isize) as i32 > cb {
                                            if *p.offset(pixel[11] as isize) as i32 > cb {
                                                current_block_218 = 2;
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else if *p.offset(pixel[10] as isize) as i32 > cb {
                                        if *p.offset(pixel[11] as isize) as i32 > cb {
                                            if *p.offset(pixel[12] as isize) as i32 > cb {
                                                current_block_218 = 2;
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else if *p.offset(pixel[10] as isize) as i32 > cb {
                                    if *p.offset(pixel[11] as isize) as i32 > cb {
                                        if *p.offset(pixel[12] as isize) as i32 > cb {
                                            if *p.offset(pixel[13] as isize) as i32 > cb {
                                                current_block_218 = 2;
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else if *p.offset(pixel[10] as isize) as i32 > cb {
                                if *p.offset(pixel[11] as isize) as i32 > cb {
                                    if *p.offset(pixel[12] as isize) as i32 > cb {
                                        if *p.offset(pixel[13] as isize) as i32 > cb {
                                            if *p.offset(pixel[14] as isize) as i32 > cb {
                                                current_block_218 = 2;
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else {
                                current_block_218 = 3;
                            }
                        } else if *p.offset(pixel[10] as isize) as i32 > cb {
                            if *p.offset(pixel[11] as isize) as i32 > cb {
                                if *p.offset(pixel[12] as isize) as i32 > cb {
                                    if *p.offset(pixel[13] as isize) as i32 > cb {
                                        if *p.offset(pixel[14] as isize) as i32 > cb {
                                            if *p.offset(pixel[15] as isize) as i32 > cb {
                                                current_block_218 = 2;
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else {
                                current_block_218 = 3;
                            }
                        } else {
                            current_block_218 = 3;
                        }
                    } else {
                        current_block_218 = 3;
                    }
                } else {
                    current_block_218 = 3;
                }
            } else if (*p.offset(pixel[7] as isize) as i32) < c_b {
                if (*p.offset(pixel[8] as isize) as i32) < c_b {
                    if (*p.offset(pixel[9] as isize) as i32) < c_b {
                        if (*p.offset(pixel[6] as isize) as i32) < c_b {
                            if (*p.offset(pixel[5] as isize) as i32) < c_b {
                                if (*p.offset(pixel[4] as isize) as i32) < c_b {
                                    if (*p.offset(pixel[3] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[2] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[1] as isize) as i32) < c_b {
                                                current_block_218 = 2;
                                            } else if (*p.offset(pixel[10] as isize) as i32) < c_b {
                                                current_block_218 = 2;
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else if (*p.offset(pixel[10] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[11] as isize) as i32) < c_b {
                                                current_block_218 = 2;
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else if (*p.offset(pixel[10] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[11] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[12] as isize) as i32) < c_b {
                                                current_block_218 = 2;
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else if (*p.offset(pixel[10] as isize) as i32) < c_b {
                                    if (*p.offset(pixel[11] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[12] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[13] as isize) as i32) < c_b {
                                                current_block_218 = 2;
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else if (*p.offset(pixel[10] as isize) as i32) < c_b {
                                if (*p.offset(pixel[11] as isize) as i32) < c_b {
                                    if (*p.offset(pixel[12] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[13] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[14] as isize) as i32) < c_b {
                                                current_block_218 = 2;
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else {
                                current_block_218 = 3;
                            }
                        } else if (*p.offset(pixel[10] as isize) as i32) < c_b {
                            if (*p.offset(pixel[11] as isize) as i32) < c_b {
                                if (*p.offset(pixel[12] as isize) as i32) < c_b {
                                    if (*p.offset(pixel[13] as isize) as i32) < c_b {
                                        if (*p.offset(pixel[14] as isize) as i32) < c_b {
                                            if (*p.offset(pixel[15] as isize) as i32) < c_b {
                                                current_block_218 = 2;
                                            } else {
                                                current_block_218 = 3;
                                            }
                                        } else {
                                            current_block_218 = 3;
                                        }
                                    } else {
                                        current_block_218 = 3;
                                    }
                                } else {
                                    current_block_218 = 3;
                                }
                            } else {
                                current_block_218 = 3;
                            }
                        } else {
                            current_block_218 = 3;
                        }
                    } else {
                        current_block_218 = 3;
                    }
                } else {
                    current_block_218 = 3;
                }
            } else {
                current_block_218 = 3;
            }
            match current_block_218 {
                2 => {
                    if num_corners == rsize {
                        rsize *= 2;
                        let new_ret_corners: *mut xy = realloc(
                            ret_corners as *mut core::ffi::c_void,
                            (::core::mem::size_of::<xy>() as usize).wrapping_mul(rsize as usize),
                        ) as *mut xy;
                        if new_ret_corners.is_null() {
                            free(ret_corners as *mut core::ffi::c_void);
                            return 0 as *mut xy;
                        }
                        ret_corners = new_ret_corners;
                    }
                    (*ret_corners.offset(num_corners as isize)).x = x;
                    (*ret_corners.offset(num_corners as isize)).y = y;
                    num_corners += 1;
                }
                _ => {}
            }
            x += 1;
        }
        y += 1;
    }
    *ret_num_corners = num_corners;
    return ret_corners;
}
