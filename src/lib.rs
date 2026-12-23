//! Ferrisma — an experimental, pipeline-first image processing engine.
//!
//! Ferrisma's primary processing API is [`recipe`] with [`pipeline::Engine::run`]
//! (ADR-0045): declare one source, one or more variants (crops), and one or more
//! output targets, and let the engine decode once and produce every target. The
//! single-image [`pipeline`] facade (`transcode`, `inspect`,
//! `Engine::transcode_batch`) remains available during 0.x previews.
//!
//! By default, all built-in formats (JPEG, PNG, WebP, AVIF, JPEG XL) and ICC
//! color management are enabled (`default = ["full"]`). Use
//! `default-features = false` for the codec-free core, or
//! `default-features = false` with `features = ["portable"]` (every format
//! except AVIF) or individual codec features when targeting `panic = "abort"`
//! or platforms outside AVIF's supported native targets.
//!
//! ```no_run
//! use ferrisma::pipeline::{Engine, InputProfilePolicy, OutputFormat, Threads};
//! use ferrisma::recipe::{Crop, Focus, Layout, Quality, Recipe, Source};
//!
//! let recipe = Recipe::new()
//!     .variant(Crop::aspect(16, 9).focus(Focus::Metadata))
//!         .layout(Layout::css(480).densities([1, 2, 3]))
//!         .formats([OutputFormat::Avif, OutputFormat::WebP])
//!         .quality(Quality::High)
//!     .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);
//! let engine = Engine::new(Threads::Automatic)?;
//! let outputs = engine.run(Source::path("photo.jpg"), &recipe)?;
//! assert_eq!(outputs.report.decoder_requests, 1);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! A minor 0.x release may still change the facade. ADR-0040 and
//! `docs/compatibility.md` record the compatibility policy that binds from
//! 1.0.0, and ADR-0045 describes the recipe API.
//!
//! See `docs/architecture.md` and `docs/adr/` in the repository.

#![forbid(unsafe_code)]
#![warn(missing_docs)]
// A backend-only build exposes the row encoder facade but has no built-in
// sink; some experimental internals are unreachable outside tests. With a
// built-in sink, dead code is reported, except scoped architecture experiments.
#![cfg_attr(
    all(
        not(test),
        not(any(
            feature = "jpeg-write",
            feature = "webp-write",
            feature = "png-write",
            feature = "jpeg-xl-write"
        ))
    ),
    allow(dead_code)
)]

mod cancellation;
// The shared command accepts an external backend without a built-in writer;
// missing decoder adapters report `FeatureDisabled`. Internal to the binary
// and adapter crates (ADR-0040 owner decision 2026-12-08).
#[doc(hidden)]
pub mod cli;
#[cfg(feature = "icc")]
mod cms;
mod codecs;
mod color;
mod color_contract;
mod composite;
#[cfg_attr(
    not(test),
    allow(
        dead_code,
        reason = "encoded-sample resize baseline, exercised by tests (ADR-0013)"
    )
)]
mod decoded_resize;
mod decoder;
mod discarded;
mod encoder_backend;
mod error;
#[cfg_attr(
    not(test),
    allow(
        dead_code,
        reason = "Gray8 vertical-slice executor, exercised by tests (ADR-0008)"
    )
)]
mod execute;
mod extend;
mod fast_execute;
mod flatten;
mod geometry;
mod graph;
mod gray;
mod hdr;
#[cfg(feature = "jpeg-write")]
mod jpeg_sink;
#[cfg(feature = "jpeg-xl-write")]
mod jxl_sink;
#[cfg_attr(
    not(test),
    allow(
        dead_code,
        reason = "strict linear-sRGB bilinear reference, exercised by tests (ADR-0014)"
    )
)]
mod linear_srgb;
mod memory;
mod metadata;
#[cfg(any(test, all(feature = "avif-read", feature = "avif-write")))]
mod native_yuv;
mod orientation;
mod output_depth;
#[cfg(feature = "avif-write")]
mod own_avif;
mod parallel_execute;
pub mod pipeline;
mod plan;
#[cfg_attr(
    not(test),
    allow(
        dead_code,
        reason = "borrowed YUV420P10 experiment, exercised by tests (ADR-0011)"
    )
)]
mod planar;
#[cfg(feature = "png-write")]
mod png_sink;
mod quality;
mod quality_execute;
pub mod recipe;
mod resize_geometry;
mod sharpen;
#[cfg_attr(
    not(test),
    allow(
        dead_code,
        reason = "borrowed planar surface contract, exercised by tests (ADR-0011)"
    )
)]
mod surface;
mod thread_spawn;
#[cfg(feature = "webp-write")]
mod webp_sink;
mod working_color;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod planar_tests;

#[cfg(test)]
mod quality_tests;

#[cfg(test)]
mod quality_execute_tests;

#[cfg(test)]
mod fast_execute_tests;

#[cfg(test)]
mod decoder_tests;

#[cfg(test)]
mod decoded_resize_tests;

#[cfg(test)]
mod linear_srgb_tests;

#[cfg(test)]
mod working_color_tests;

#[cfg(test)]
mod color_contract_tests;

#[cfg(all(test, feature = "jpeg-read", feature = "avif-write"))]
mod pipeline_tests;

#[cfg(all(test, feature = "webp-read", feature = "avif-write"))]
mod webp_pipeline_tests;

#[cfg(all(test, feature = "webp-read", feature = "webp-write"))]
mod webp_output_tests;

#[cfg(all(test, feature = "jpeg-xl-write"))]
mod jxl_output_tests;

#[cfg(all(test, feature = "jpeg-xl-write"))]
mod jxl_lossy_tests;

#[cfg(all(test, feature = "jpeg-read", not(feature = "avif-write")))]
mod backend_only_tests;

#[cfg(test)]
mod hardening_tests;

#[cfg(test)]
mod test_support;

#[cfg(all(
    test,
    feature = "jpeg-read",
    feature = "webp-read",
    feature = "webp-write",
    feature = "jpeg-xl-read",
    feature = "avif-read",
    feature = "avif-write",
    feature = "icc"
))]
mod refusal_reason_tests;

#[cfg(all(test, feature = "jpeg-xl-read"))]
mod jxl_color_tests;

#[cfg(all(test, feature = "jpeg-xl-read"))]
mod jxl_linear_tests;

#[cfg(all(test, feature = "jpeg-xl-write", feature = "jpeg-xl-read"))]
mod jxl_alpha_tests;
