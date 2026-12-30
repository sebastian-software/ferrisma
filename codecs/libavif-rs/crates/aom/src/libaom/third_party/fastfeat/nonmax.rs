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

// Ported from upstream/aom/third_party/fastfeat/nonmax.c.

#![forbid(unsafe_code)]

use crate::platform::c_assert;
use crate::types::xy;

pub(crate) fn nonmax_suppression(corners: &[xy], scores: &[i32]) -> Option<(Vec<xy>, Vec<i32>)> {
    let sz = corners.len();
    if sz == 0 || scores.len() < sz {
        return Some((Vec::new(), Vec::new()));
    }

    let last_row = corners[sz - 1].y;
    if last_row < 0 {
        return Some((Vec::new(), Vec::new()));
    }
    let row_table_len = (last_row as usize).checked_add(1)?;

    let mut ret_nonmax = Vec::new();
    ret_nonmax.try_reserve_exact(sz).ok()?;
    let mut nonmax_scores = Vec::new();
    nonmax_scores.try_reserve_exact(sz).ok()?;
    let mut row_start = Vec::new();
    row_start.try_reserve_exact(row_table_len).ok()?;
    row_start.resize(row_table_len, -1i32);

    let mut prev_row = -1i32;
    for (i, c) in corners.iter().enumerate() {
        if c.y != prev_row {
            row_start[c.y as usize] = i as i32;
            prev_row = c.y;
        }
    }

    let mut point_above = 0usize;
    let mut point_below = 0usize;

    for i in 0..sz {
        let score = scores[i];
        let pos = corners[i];
        c_assert!(
            pos.y <= last_row,
            c"pos.y <= last_row",
            c"upstream/aom/third_party/fastfeat/nonmax.c",
            107,
            c"aom_nonmax_suppression"
        );

        // Check left neighbor.
        if i > 0
            && corners[i - 1].x == pos.x - 1
            && corners[i - 1].y == pos.y
            && scores[i - 1] >= score
        {
            continue;
        }

        // Check right neighbor.
        if i + 1 < sz
            && corners[i + 1].x == pos.x + 1
            && corners[i + 1].y == pos.y
            && scores[i + 1] >= score
        {
            continue;
        }

        // Check above row (if present).
        if pos.y > 0 {
            let above_start = row_start[(pos.y - 1) as usize];
            if above_start != -1 {
                if corners[point_above].y < pos.y - 1 {
                    point_above = above_start as usize;
                }
                while point_above < sz
                    && corners[point_above].y < pos.y
                    && corners[point_above].x < pos.x - 1
                {
                    point_above += 1;
                }
                let mut suppressed = false;
                let mut j = point_above;
                while j < sz && corners[j].y < pos.y && corners[j].x <= pos.x + 1 {
                    let x = corners[j].x;
                    if (x == pos.x - 1 || x == pos.x || x == pos.x + 1) && scores[j] >= score {
                        suppressed = true;
                        break;
                    }
                    j += 1;
                }
                if suppressed {
                    continue;
                }
            }
        }

        // Check below row (if present).
        if pos.y + 1 < last_row + 1 && point_below < sz {
            let below_start = row_start[(pos.y + 1) as usize];
            if below_start != -1 {
                if corners[point_below].y < pos.y + 1 {
                    point_below = below_start as usize;
                }
                while point_below < sz
                    && corners[point_below].y == pos.y + 1
                    && corners[point_below].x < pos.x - 1
                {
                    point_below += 1;
                }
                let mut suppressed = false;
                let mut j = point_below;
                while j < sz && corners[j].y == pos.y + 1 && corners[j].x <= pos.x + 1 {
                    let x = corners[j].x;
                    if (x == pos.x - 1 || x == pos.x || x == pos.x + 1) && scores[j] >= score {
                        suppressed = true;
                        break;
                    }
                    j += 1;
                }
                if suppressed {
                    continue;
                }
            }
        }

        ret_nonmax.push(pos);
        nonmax_scores.push(score);
    }

    Some((ret_nonmax, nonmax_scores))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nonmax_keeps_strict_local_maxima_in_8_neighborhood() {
        let corners = [
            xy { x: 4, y: 4 },
            xy { x: 5, y: 4 },
            xy { x: 4, y: 5 },
            xy { x: 5, y: 5 },
            xy { x: 10, y: 5 },
            xy { x: 11, y: 5 },
        ];
        // At (4..=5, 4..=5) the strict max is (5, 5) with score 90.
        // At (10, 5) and (11, 5) equal scores suppress both (upstream `>=`).
        let scores = [30, 50, 40, 90, 60, 60];
        let (kept, kept_scores) = nonmax_suppression(&corners, &scores).unwrap();
        assert_eq!(kept.len(), 1);
        assert_eq!((kept[0].x, kept[0].y), (5, 5));
        assert_eq!(kept_scores, vec![90]);
    }

    #[test]
    fn nonmax_handles_empty_input() {
        let (kept, scores) = nonmax_suppression(&[], &[]).unwrap();
        assert!(kept.is_empty());
        assert!(scores.is_empty());
    }
}
