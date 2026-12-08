// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! `JxlButteraugliComparator` from lib/jxl/enc_butteraugli_comparator.{h,cc}.

use super::base::status::{Status, StatusCode};
use super::butteraugli::{
    ButteraugliComparator, ButteraugliParams, butteraugli_fuzzy_inverse,
    butteraugli_score_from_diffmap,
};
use super::cms_interface::JxlCmsInterface;
use super::color_encoding_internal::ColorEncoding;
use super::enc_comparator::Comparator;
use super::enc_image_bundle::transform_if_needed;
use super::image::{Image3F, ImageF};
use super::image_bundle::ImageBundle;

pub struct JxlButteraugliComparator<'a> {
    params: ButteraugliParams,
    cms: &'a JxlCmsInterface,
    comparator: Option<ButteraugliComparator>,
    xsize: usize,
    ysize: usize,
    intensity_target: f32,
}

impl<'a> JxlButteraugliComparator<'a> {
    pub fn new(params: ButteraugliParams, cms: &'a JxlCmsInterface) -> Self {
        Self {
            params,
            cms,
            comparator: None,
            xsize: 0,
            ysize: 0,
            intensity_target: 0.0,
        }
    }

    pub fn set_linear_reference_image(&mut self, linear: &Image3F) -> Status {
        self.comparator = Some(ButteraugliComparator::make(linear, self.params)?);
        self.xsize = linear.xsize();
        self.ysize = linear.ysize();
        Ok(())
    }
}

impl Comparator for JxlButteraugliComparator<'_> {
    unsafe fn set_reference_image(&mut self, ref_image: &ImageBundle<'_>) -> Status {
        let memory_manager = ref_image.memory_manager();
        let metadata = ref_image.metadata().expect("ref metadata").clone();
        let mut store = ImageBundle::new_in(memory_manager, Some(&metadata));
        let target = ColorEncoding::linear_srgb(ref_image.c_current().is_gray());
        // SAFETY: Caller upholds CMS contract.
        let ref_linear =
            unsafe { transform_if_needed(ref_image, target, self.cms, None, &mut store)? };
        self.comparator = Some(ButteraugliComparator::make(
            ref_linear.color(),
            self.params,
        )?);
        self.xsize = ref_image.xsize();
        self.ysize = ref_image.ysize();
        self.intensity_target = ref_image
            .metadata()
            .expect("ref metadata")
            .intensity_target();
        Ok(())
    }

    unsafe fn compare_with(
        &self,
        actual: &ImageBundle<'_>,
        diffmap: Option<&mut ImageF>,
        score: Option<&mut f32>,
    ) -> Status {
        let Some(ref comparator) = self.comparator else {
            return Err(StatusCode::GenericError);
        };
        if self.xsize != actual.xsize() || self.ysize != actual.ysize() {
            return Err(StatusCode::GenericError);
        }
        let memory_manager = actual.memory_manager();
        let metadata = actual.metadata().expect("actual metadata").clone();
        let mut store = ImageBundle::new_in(memory_manager, Some(&metadata));
        let target = ColorEncoding::linear_srgb(actual.c_current().is_gray());
        // SAFETY: Caller upholds CMS contract.
        let actual_linear =
            unsafe { transform_if_needed(actual, target, self.cms, None, &mut store)? };

        let mut temp_diffmap = ImageF::create_in(self.xsize, self.ysize, 0, memory_manager)?;
        let actual_it = actual
            .metadata()
            .expect("actual metadata")
            .intensity_target();
        let scaled_store = if self.intensity_target != 0.0 && actual_it != self.intensity_target {
            let mut scaled = Image3F::create_in(self.xsize, self.ysize, memory_manager)?;
            let scale = actual_it / self.intensity_target;
            for c in 0..3 {
                for y in 0..self.ysize {
                    let src_row = actual_linear.color().plane_row(c, y);
                    let dst_row = scaled.plane_row_mut(c, y);
                    for x in 0..self.xsize {
                        dst_row[x] = scale * src_row[x];
                    }
                }
            }
            Some(scaled)
        } else {
            None
        };
        let actual_color = scaled_store
            .as_ref()
            .unwrap_or_else(|| actual_linear.color());

        comparator.diffmap(actual_color, &mut temp_diffmap)?;

        if let Some(score) = score {
            *score = butteraugli_score_from_diffmap(&temp_diffmap, Some(&self.params)) as f32;
        }
        if let Some(diffmap) = diffmap {
            diffmap.swap(&mut temp_diffmap);
        }
        Ok(())
    }

    fn good_quality_score(&self) -> f32 {
        butteraugli_fuzzy_inverse(1.5) as f32
    }

    fn bad_quality_score(&self) -> f32 {
        butteraugli_fuzzy_inverse(0.5) as f32
    }
}
