// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.
// Known answers, original stack semantics, and sample/ownership integration.

use jxl::jxl::base::data_parallel::ThreadPool;
use jxl::jxl::base::status::StatusCode;
use jxl::jxl::hwy::{DispatchScope, decoder_default_target};
use jxl::jxl::modular::encoding::context_predict::weighted;
use jxl::jxl::modular::modular_image::{Channel, Image};
use jxl::jxl::modular::options::Predictor;
use jxl::jxl::modular::transform::enc_rct::fwd_rct;
use jxl::jxl::modular::transform::enc_squeeze::fwd_squeeze;
use jxl::jxl::modular::transform::palette::{inv_palette, palette_internal::get_palette_value};
use jxl::jxl::modular::transform::rct::inv_rct;
use jxl::jxl::modular::transform::squeeze::{
    default_squeeze_parameters, inv_squeeze, meta_squeeze, smooth_tendency,
};
use jxl::jxl::modular::transform::squeeze_params::SqueezeParams;
use jxl::jxl::modular::transform::transform::{Transform, TransformId};
use jxl::threads::thread_parallel_runner::{
    jxl_thread_parallel_runner, jxl_thread_parallel_runner_create,
    jxl_thread_parallel_runner_destroy,
};

#[test]
fn implicit_palette_known_colors_and_empty_single_palette_keep_clamp_order() {
    assert_eq!(get_palette_value(&[], 0, 0, 0, 0, 8), 32);
    assert_eq!(get_palette_value(&[], 4, 1, 0, 0, 8), 95);
    assert_eq!(get_palette_value(&[], 16, 2, 0, 0, 8), 95);
    assert_eq!(get_palette_value(&[], 64, 0, 0, 0, 8), 0);
    assert_eq!(get_palette_value(&[], 68, 0, 0, 0, 8), 255);
    assert_eq!(get_palette_value(&[], -2, 0, 0, 0, 8), 4);
    assert_eq!(get_palette_value(&[], -3, 0, 0, 0, 8), -4);
    assert_eq!(get_palette_value(&[], -145, 0, 0, 0, 8), 4);
    let mut image = Image::create(4, 1, 8, 0).unwrap();
    image.nb_meta_channels = 1;
    image.channel.push(Channel::create(0, 1).unwrap());
    image.channel.push(Channel::create(4, 1).unwrap());
    image.channel[1].row_mut(0)[..4].copy_from_slice(&[i32::MIN, -1, 0, i32::MAX]);
    inv_palette(
        &mut image,
        0,
        0,
        0,
        Predictor::ZERO,
        &weighted::Header::default(),
        None,
    )
    .unwrap();
    assert_eq!(&image.channel[0].row(0)[..4], &[32, 32, 0, 0]);
    assert_eq!(image.nb_meta_channels, 0);
}
#[test]
fn palette_rows_expand_rgb_indices_and_keep_original_index_channel_tag() {
    let mut image = Image::create(3, 1, 8, 0).unwrap();
    image.nb_meta_channels = 1;
    let mut palette = Channel::create(2, 3).unwrap();
    for (y, colors) in [[10, 20], [30, 40], [50, 60]].into_iter().enumerate() {
        palette.row_mut(y)[..2].copy_from_slice(&colors);
    }
    image.channel.push(palette);
    let mut index = Channel::create(3, 1).unwrap();
    index.component = 7;
    index.row_mut(0)[..3].copy_from_slice(&[1, 0, 1]);
    image.channel.push(index);
    inv_palette(
        &mut image,
        0,
        2,
        0,
        Predictor::ZERO,
        &weighted::Header::default(),
        None,
    )
    .unwrap();
    for (c, expected) in [[20, 10, 20], [40, 30, 40], [60, 50, 60]]
        .into_iter()
        .enumerate()
    {
        assert_eq!(&image.channel[c].row(0)[..3], &expected);
    }
    assert_eq!(
        image
            .channel
            .iter()
            .map(|c| c.component)
            .collect::<Vec<_>>(),
        [7, -1, -1]
    );
}
#[test]
fn squeeze_signed_rounding_and_odd_rasters_round_trip_through_default_schedule() {
    assert_eq!(smooth_tendency(3, 2, 1), 1);
    assert_eq!(smooth_tendency(1, 2, 3), -1);
    assert_eq!(smooth_tendency(3, 1, 2), 0);
    let mut image = Image::create(17, 9, 16, 3).unwrap();
    for (c, ch) in image.channel.iter_mut().enumerate() {
        for y in 0..9 {
            for x in 0..17 {
                ch.row_mut(y)[x] = ((x * 17 + y * 137 + c * 377) % 65536) as i32 - 32768;
            }
        }
    }
    let original = Image::clone_image(&image).unwrap();
    let mut parameters = Vec::new();
    default_squeeze_parameters(&mut parameters, &image);
    assert!(parameters.len() > 2);
    fwd_squeeze(&mut image, parameters.clone()).unwrap();
    assert!(image.channel.len() > 3);
    inv_squeeze(&mut image, &parameters, None).unwrap();
    assert_eq!(image.channel.len(), 3);
    for c in 0..3 {
        for y in 0..9 {
            assert_eq!(
                &image.channel[c].row(y)[..17],
                &original.channel[c].row(y)[..17]
            );
        }
    }
    let mut one = Image::create(1, 1, 8, 1).unwrap();
    one.channel[0].row_mut(0)[0] = -1;
    assert_eq!(
        fwd_squeeze(&mut one, Vec::new()),
        Err(StatusCode::GenericError)
    );
    assert_eq!(one.channel[0].row(0)[0], -1);
}
#[test]
fn metadata_failure_keeps_incremented_meta_count_and_completed_channel_change() {
    let mut image = Image::create(3, 1, 8, 1).unwrap();
    let mut empty = Channel::create(0, 1).unwrap();
    empty.component = 1;
    image.channel.push(empty);
    image.nb_meta_channels = 2;
    let mut p = vec![SqueezeParams {
        horizontal: true,
        in_place: true,
        begin_c: 0,
        num_c: 2,
    }];
    assert_eq!(
        meta_squeeze(&mut image, &mut p),
        Err(StatusCode::GenericError)
    );
    assert_eq!(image.nb_meta_channels, 4);
    assert_eq!(image.channel.len(), 3);
    assert_eq!((image.channel[0].w, image.channel[0].hshift), (2, 1));
    assert_eq!((image.channel[1].w, image.channel[2].w), (0, 1));
}
#[test]
#[allow(
    clippy::needless_range_loop,
    reason = "Keep the index loops; stable Clippy versions differ."
)]
fn inverse_stack_pops_successes_retains_failure_and_restores_complete_rct_squeeze_chain() {
    let mut image = Image::create(17, 9, 16, 3).unwrap();
    for c in 0..3 {
        for y in 0..9 {
            for x in 0..17 {
                image.channel[c].row_mut(y)[x] = (c * 4096 + y * 31 + x) as i32 - 32768;
            }
        }
    }
    let original = Image::clone_image(&image).unwrap();
    let rct = Transform::new(TransformId::RCT);
    fwd_rct(&mut image, 0, rct.rct_type as usize).unwrap();
    image.transform.push(rct);
    let mut squeeze = Transform::new(TransformId::SQUEEZE);
    default_squeeze_parameters(&mut squeeze.squeezes, &image);
    fwd_squeeze(&mut image, squeeze.squeezes.clone()).unwrap();
    image.transform.push(squeeze);
    image.undo_transforms(&weighted::Header::default(), None);
    assert!(!image.error);
    assert!(image.transform.is_empty());
    for c in 0..3 {
        for y in 0..9 {
            assert_eq!(
                &image.channel[c].row(y)[..17],
                &original.channel[c].row(y)[..17]
            );
        }
    }
    image.transform.push(Transform::new(TransformId::INVALID));
    image.transform.push(Transform {
        rct_type: 0,
        ..Transform::new(TransformId::RCT)
    });
    image.undo_transforms(&weighted::Header::default(), None);
    assert!(image.error);
    assert_eq!(image.transform.len(), 1);
    assert_eq!(image.transform[0].id, TransformId::INVALID);
}
/// RunOnPool narrows its range end to uint32_t, so a height of 2^32 schedules
/// no row and leaves the samples alone.
#[test]
fn a_row_count_that_wraps_to_zero_schedules_no_task() {
    let image = |channels: i32| {
        let mut image = Image::create(3, 1, 16, channels).unwrap();
        for (c, channel) in image.channel.iter_mut().enumerate() {
            for x in 0..3 {
                channel.row_mut(0)[x] = (c * 3 + x) as i32;
            }
            channel.h = 1 << 32;
        }
        image
    };
    for target in [None, decoder_default_target()] {
        let mut rct = image(3);
        DispatchScope::decoding(target).enter(|| inv_rct(&mut rct, 0, 6, None).unwrap());
        for (channel, first) in rct.channel.iter().zip([0, 3, 6]) {
            assert_eq!(channel.row(0)[..3], [first, first + 1, first + 2]);
        }
    }
    let mut palette = image(1);
    palette.nb_meta_channels = 1;
    palette.channel.insert(0, Channel::create(4, 1).unwrap());
    let wp_header = weighted::Header::default();
    inv_palette(&mut palette, 0, 0, 0, Predictor::ZERO, &wp_header, None).unwrap();
    assert_eq!(palette.channel[0].row(0)[..3], [0, 1, 2]);
}

/// The inverse transforms' tasks write disjoint rows, columns or channels, so
/// their samples do not depend on the runner, on either dispatch path.
#[test]
fn inverse_transforms_do_not_depend_on_the_runner() {
    // SAFETY: A null manager selects the default allocator.
    let runner = unsafe { jxl_thread_parallel_runner_create(std::ptr::null(), 4) };
    // SAFETY: The runner obeys parallel_runner.h and outlives the pool.
    let pool = unsafe { ThreadPool::new(Some(jxl_thread_parallel_runner), runner) };
    let samples = |image: &Image| -> Vec<Vec<i32>> {
        let rows = |c: &Channel| (0..c.h).flat_map(|y| c.row(y)[..c.w].to_vec()).collect();
        image.channel.iter().map(rows).collect()
    };
    let noise = |w: usize, h: usize, channels: usize, range: i32| {
        let mut image = Image::create(w, h, 8, channels as i32).unwrap();
        let mut state = 0x9E37_79B9_u32;
        for channel in &mut image.channel {
            for y in 0..h {
                for sample in &mut channel.row_mut(y)[..w] {
                    state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    *sample = (state >> 8) as i32 % range;
                }
            }
        }
        image
    };
    type Inverse<'a> = Box<dyn Fn(&mut Image, Option<&ThreadPool>) + 'a>;
    let mut cases: Vec<(String, Image, Inverse<'_>)> = Vec::new();
    for rct_type in 0..42 {
        cases.push((
            format!("rct {rct_type}"),
            noise(131, 67, 3, 256),
            Box::new(move |image, pool| inv_rct(image, 0, rct_type, pool).unwrap()),
        ));
    }
    for (w, h) in [(131, 67), (128, 64), (9, 3), (300, 1), (1, 300)] {
        let mut image = noise(w, h, 3, 256);
        let mut parameters = Vec::new();
        default_squeeze_parameters(&mut parameters, &image);
        fwd_squeeze(&mut image, parameters.clone()).unwrap();
        cases.push((
            format!("squeeze {w}x{h}"),
            image,
            Box::new(move |image, pool| inv_squeeze(image, &parameters, pool).unwrap()),
        ));
    }
    for (channels, deltas, predictor) in [
        (1, 0, Predictor::ZERO),
        (3, 0, Predictor::ZERO),
        (3, 5, Predictor::GRADIENT),
        (3, 5, Predictor::WEIGHTED),
    ] {
        let mut image = noise(131, 67, 1, 24);
        let palette = noise(20, channels, 1, 256).channel.remove(0);
        image.channel.insert(0, palette);
        image.nb_meta_channels = 1;
        cases.push((
            format!("palette {channels} {deltas} {}", predictor.0),
            image,
            Box::new(move |image, pool| {
                let header = weighted::Header::default();
                inv_palette(image, 0, 20, deltas, predictor, &header, pool).unwrap();
            }),
        ));
    }
    for target in [None, decoder_default_target()] {
        for (name, image, inverse) in &cases {
            let mut serial = Image::clone_image(image).unwrap();
            let mut threaded = Image::clone_image(image).unwrap();
            DispatchScope::decoding(target).enter(|| {
                inverse(&mut serial, None);
                inverse(&mut threaded, Some(&pool));
            });
            assert_eq!(samples(&serial), samples(&threaded), "{name} {target:?}");
        }
    }
    // SAFETY: The runner is live and idle, and the pool is not used again.
    unsafe { jxl_thread_parallel_runner_destroy(runner) };
}
