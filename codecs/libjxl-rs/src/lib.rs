//! A mechanical port of the pinned libjxl implementation.
//!
//! Each module names the upstream source it translates and what it leaves
//! untranslated. The public decoder, encoder, statistics, and parallel runner
//! APIs are translated in full. Their unmangled C ABI (`decode.h`, `encode.h`,
//! `stats.h`, `thread_parallel_runner.h`, `resizable_parallel_runner.h`),
//! used only by the port's C ABI oracle harnesses, lives in the separate
//! unpublished `abi/` crate (`ferrisma-libjxl-abi`, issue #496). The low-level
//! Rust API is not stable.

pub mod brotli;
pub mod jxl;
pub mod skcms;
pub mod threads;

/// The crate-private items that the C ABI crate (`abi/`, issue #496) needs.
/// Compiled only with the `abi-internals` feature, which only that crate
/// enables; not part of the API, and without a compatibility promise. Each
/// function forwards to the crate-private item it names.
#[cfg(feature = "abi-internals")]
#[doc(hidden)]
pub mod abi_internals {
    use crate::jxl::encode::{JxlEncoder, JxlEncoderFrameSettings};

    /// Reads the owning encoder pointer from a raw `JxlEncoderFrameSettings`
    /// without creating an intermediate Rust reference.
    ///
    /// # Safety
    /// `settings` must be non-null and point to a live `JxlEncoderFrameSettings`.
    pub unsafe fn frame_settings_encoder(
        settings: *const JxlEncoderFrameSettings,
    ) -> *const JxlEncoder {
        // SAFETY: Forwards the caller's live-settings contract.
        unsafe { crate::jxl::encode::frame_settings_encoder(settings) }
    }
}
