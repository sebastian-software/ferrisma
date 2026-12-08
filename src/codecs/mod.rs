//! Optional read-only codec adapters; no codec depends on the graph itself.
#[cfg(any(feature = "jpeg-read", feature = "webp-read"))]
mod exif;
#[cfg(feature = "jpeg-read")]
pub(crate) mod jpeg;
#[cfg(feature = "jpeg-xl-read")]
pub(crate) mod jxl;
#[cfg(feature = "jpeg-xl-read")]
mod jxl_container;
pub(crate) mod memory;

#[cfg(feature = "avif-read")]
pub(crate) mod avif;
#[cfg(feature = "avif-read")]
mod avif_meta;
#[cfg(feature = "webp-read")]
pub(crate) mod webp;
