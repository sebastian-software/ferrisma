//! The original libavif: its functions, and owners for its objects.

use std::ffi::{c_char, c_int, CStr};
use std::mem::offset_of;
use std::ptr::{null, NonNull};
use std::slice;

use avif::types::*;

use crate::{Look, Plane};

#[allow(improper_ctypes)] // The data of the port behind a pointer is not C.
extern "C" {
    static oracle_layout: [usize; 0]; // Its length is the next one.
    static oracle_layout_count: usize;

    pub fn avifDecoderCreate() -> *mut avifDecoder;
    pub fn avifDecoderDecodedRowCount(decoder: *const avifDecoder) -> u32;
    pub fn avifDecoderDestroy(decoder: *mut avifDecoder);
    pub fn avifDecoderIsKeyframe(decoder: *const avifDecoder, index: u32) -> avifBool;
    pub fn avifDecoderNearestKeyframe(decoder: *const avifDecoder, index: u32) -> u32;
    pub fn avifDecoderNextImage(decoder: *mut avifDecoder) -> avifResult;
    pub fn avifDecoderNthImage(decoder: *mut avifDecoder, index: u32) -> avifResult;
    pub fn avifDecoderNthImageMaxExtent(
        decoder: *const avifDecoder,
        index: u32,
        extent: *mut avifExtent,
    ) -> avifResult;
    pub fn avifDecoderNthImageTiming(
        decoder: *const avifDecoder,
        index: u32,
        timing: *mut avifImageTiming,
    ) -> avifResult;
    pub fn avifDecoderParse(decoder: *mut avifDecoder) -> avifResult;
    pub fn avifDecoderReset(decoder: *mut avifDecoder) -> avifResult;
    pub fn avifDecoderSetIO(decoder: *mut avifDecoder, io: *mut avifIO);
    pub fn avifDecoderSetIOMemory(
        decoder: *mut avifDecoder,
        data: *const u8,
        size: usize,
    ) -> avifResult;
    pub fn avifDecoderSetSource(decoder: *mut avifDecoder, source: avifDecoderSource)
        -> avifResult;
    pub fn avifEncoderAddImage(
        encoder: *mut avifEncoder,
        image: *const avifImage,
        duration: u64,
        flags: avifAddImageFlags,
    ) -> avifResult;
    pub fn avifEncoderCreate() -> *mut avifEncoder;
    pub fn avifEncoderDestroy(encoder: *mut avifEncoder);
    pub fn avifEncoderFinish(encoder: *mut avifEncoder, output: *mut avifRWData) -> avifResult;
    pub fn avifEncoderSetCodecSpecificOption(
        encoder: *mut avifEncoder,
        key: *const c_char,
        value: *const c_char,
    ) -> avifResult;
    fn avifImageAllocatePlanes(image: *mut avifImage, planes: avifPlanesFlags) -> avifResult;
    fn avifImageCreate(
        width: u32,
        height: u32,
        depth: u32,
        format: avifPixelFormat,
    ) -> *mut avifImage;
    fn avifImageDestroy(image: *mut avifImage);
    fn avifImageIsOpaque(image: *const avifImage) -> avifBool;
    fn avifImagePlane(image: *const avifImage, channel: c_int) -> *mut u8;
    fn avifImagePlaneHeight(image: *const avifImage, channel: c_int) -> u32;
    fn avifImagePlaneRowBytes(image: *const avifImage, channel: c_int) -> u32;
    fn avifImagePlaneWidth(image: *const avifImage, channel: c_int) -> u32;
    pub fn avifImageRGBToYUV(image: *mut avifImage, rgb: *const avifRGBImage) -> avifResult;
    pub fn avifImageScale(
        image: *mut avifImage,
        width: u32,
        height: u32,
        diag: *mut avifDiagnostics,
    ) -> avifResult;
    fn avifImageSetMetadataExif(image: *mut avifImage, exif: *const u8, size: usize) -> avifResult;
    fn avifImageSetMetadataXMP(image: *mut avifImage, xmp: *const u8, size: usize) -> avifResult;
    fn avifImageSetProfileICC(image: *mut avifImage, icc: *const u8, size: usize) -> avifResult;
    pub fn avifImageYUVToRGB(image: *const avifImage, rgb: *mut avifRGBImage) -> avifResult;
    pub fn avifPeekCompatibleFileType(input: *const avifROData) -> avifBool;
    pub fn avifRGBImagePremultiplyAlpha(rgb: *mut avifRGBImage) -> avifResult;
    pub fn avifRGBImageUnpremultiplyAlpha(rgb: *mut avifRGBImage) -> avifResult;
    fn avifRWDataFree(raw: *mut avifRWData);
}

/// The size of each structure and the positions of its fields
macro_rules! layout {
    ($($structure:ident { $($field:ident)* })*) => {
        [$(
            (stringify!($structure), "", size_of::<$structure>()),
            $((stringify!($structure), stringify!($field), offset_of!($structure, $field)),)*
        )*]
    };
}

/// The declarations of the port must describe the objects of the original, and the functions
/// here must not be those of the port.
pub fn check_declarations() {
    let expected = layout! {
        avifImage { width height depth yuvFormat yuvRange yuvChromaSamplePosition yuvPlanes yuvRowBytes imageOwnsYUVPlanes alphaPlane alphaRowBytes imageOwnsAlphaPlane alphaPremultiplied icc colorPrimaries transferCharacteristics matrixCoefficients clli transformFlags pasp clap irot imir exif xmp properties numProperties gainMap }
        avifEncoder { codecChoice maxThreads speed keyframeInterval timescale repetitionCount extraLayerCount quality qualityAlpha minQuantizer maxQuantizer minQuantizerAlpha maxQuantizerAlpha tileRowsLog2 tileColsLog2 autoTiling scalingMode ioStats diag data csOptions headerFormat qualityGainMap creationTime modificationTime sampleTransformRecipe width height }
        avifDecoder { codecChoice maxThreads requestedSource allowProgressive allowIncremental ignoreExif ignoreXMP imageSizeLimit imageDimensionLimit imageCountLimit strictFlags image imageIndex imageCount progressiveState imageTiming timescale duration durationInTimescales repetitionCount alphaPresent ioStats diag io data imageSequenceTrackPresent imageContentToDecode ignoreICC }
        avifRGBImage { width height depth format chromaUpsampling chromaDownsampling avoidLibYUV ignoreAlpha alphaPremultiplied isFloat maxThreads pixels rowBytes }
        avifIO { destroy read write sizeHint persistent data }
        avifIOStats { colorOBUSize alphaOBUSize }
        avifImageTiming { timescale pts ptsInTimescales duration durationInTimescales }
        avifExtent { offset size }
        avifRWData { data size }
        avifROData { data size }
        avifContentLightLevelInformationBox { maxCLL maxPALL }
        avifDiagnostics { error }
        avifGainMap { image gainMapMin gainMapMax gainMapGamma baseOffset alternateOffset baseHdrHeadroom alternateHdrHeadroom useBaseColorSpace altICC altColorPrimaries altTransferCharacteristics altMatrixCoefficients altYUVRange altDepth altPlaneCount altCLLI }
    };
    // SAFETY: `layout.c` defines both, and the second is the length of the first.
    let original: &[usize] =
        unsafe { slice::from_raw_parts((&raw const oracle_layout).cast(), oracle_layout_count) };
    assert_eq!(original.len(), expected.len());
    for ((structure, field, port), original) in expected.into_iter().zip(original) {
        assert_eq!(port, *original, "{structure} {field}");
    }
    // This happens with the feature `c-abi` of the port, which exports the same names.
    assert_ne!(
        avifDecoderParse as *const () as usize,
        avif::read::avifDecoderParse as *const () as usize
    );
}

/// The message of a function that failed.
pub fn message(diag: &avifDiagnostics) -> Option<String> {
    // SAFETY: the original always ends its messages with a null byte.
    let message = unsafe { CStr::from_ptr(diag.error.as_ptr()) };
    (!message.is_empty()).then(|| message.to_string_lossy().into_owned())
}

pub const NO_DIAGNOSTICS: avifDiagnostics = avifDiagnostics { error: [0; 256] };

/// The bytes of a buffer.
///
/// # Safety
///
/// The buffer must be empty or valid.
unsafe fn bytes(raw: &avifRWData) -> Option<Vec<u8>> {
    // SAFETY: the caller guarantees it.
    (raw.size != 0).then(|| unsafe { slice::from_raw_parts(raw.data, raw.size) }.to_vec())
}

/// A buffer that the original filled.
pub struct Output(pub avifRWData);

impl Output {
    pub fn new() -> Self {
        Self(avifRWData {
            data: std::ptr::null_mut(),
            size: 0,
        })
    }

    pub fn to_vec(&self) -> Vec<u8> {
        // SAFETY: only the original writes to the buffer.
        unsafe { bytes(&self.0) }.unwrap_or_default()
    }
}

impl Default for Output {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        // SAFETY: the original allocated the buffer, if there is one.
        unsafe { avifRWDataFree(&mut self.0) };
    }
}

/// An image of the original.
pub struct Image(NonNull<avifImage>);

impl Image {
    /// An image with the samples and properties of `look`.
    pub fn new(look: &Look) -> Self {
        // SAFETY: the pointers are valid, and the planes get as many samples as they have.
        unsafe {
            let (width, height) = look.size;
            let image = avifImageCreate(width, height, look.depth, look.format);
            let mut this = Self(NonNull::new(image).unwrap());
            if look.planes[0].is_some() {
                assert_eq!(avifImageAllocatePlanes(image, AVIF_PLANES_YUV), 0);
            }
            if look.planes[3].is_some() {
                assert_eq!(avifImageAllocatePlanes(image, AVIF_PLANES_A), 0);
            }
            let raw = this.get();
            raw.yuvRange = look.range;
            raw.yuvChromaSamplePosition = look.position;
            raw.colorPrimaries = look.cicp.0;
            raw.transferCharacteristics = look.cicp.1;
            raw.matrixCoefficients = look.cicp.2;
            raw.alphaPremultiplied = look.premultiplied.into();
            raw.clli.maxCLL = look.light.0;
            raw.clli.maxPALL = look.light.1;
            for (metadata, set) in [
                (
                    &look.icc,
                    avifImageSetProfileICC as unsafe extern "C" fn(_, _, _) -> _,
                ),
                (&look.exif, avifImageSetMetadataExif),
                (&look.xmp, avifImageSetMetadataXMP),
            ] {
                if let Some(metadata) = metadata {
                    assert_eq!(set(image, metadata.as_ptr(), metadata.len()), 0);
                }
            }
            for (channel, plane) in (0..).zip(&look.planes) {
                let Some(plane) = plane else { continue };
                let start = avifImagePlane(image, channel);
                let row_bytes = avifImagePlaneRowBytes(image, channel) as usize;
                let rows = plane.chunks_exact(avifImagePlaneWidth(image, channel) as usize);
                for (y, row) in rows.enumerate() {
                    let target = start.add(y * row_bytes);
                    if look.depth > 8 {
                        target.cast::<u16>().copy_from(row.as_ptr(), row.len());
                    } else {
                        for (x, &sample) in row.iter().enumerate() {
                            target.add(x).write(sample as u8);
                        }
                    }
                }
            }
            this
        }
    }

    pub fn as_ptr(&self) -> *mut avifImage {
        self.0.as_ptr()
    }

    pub fn get(&mut self) -> &mut avifImage {
        // SAFETY: the image is valid, and only `self` owns it.
        unsafe { self.0.as_mut() }
    }

    pub fn is_opaque(&self) -> bool {
        // SAFETY: the image is valid.
        unsafe { avifImageIsOpaque(self.0.as_ptr()) != 0 }
    }

    pub fn look(&self) -> Look {
        // SAFETY: the image is valid.
        unsafe { look(self.0.as_ref(), u32::MAX) }
    }
}

impl Drop for Image {
    fn drop(&mut self) {
        // SAFETY: only `self` owns the image.
        unsafe { avifImageDestroy(self.0.as_ptr()) };
    }
}

/// Everything about an image that the port shows as well. There are only the first `rows`
/// rows of the samples.
///
/// # Safety
///
/// The image must be valid, and these rows must have values.
pub unsafe fn look(image: &avifImage, rows: u32) -> Look {
    let transform = |flag, value| (image.transformFlags & flag != 0).then_some(value);
    // SAFETY: the caller guarantees it.
    unsafe {
        Look {
            size: (image.width, image.height),
            depth: image.depth,
            format: image.yuvFormat,
            range: image.yuvRange,
            position: image.yuvChromaSamplePosition,
            cicp: (
                image.colorPrimaries,
                image.transferCharacteristics,
                image.matrixCoefficients,
            ),
            light: (image.clli.maxCLL, image.clli.maxPALL),
            premultiplied: image.alphaPremultiplied != 0,
            transforms: image.transformFlags,
            rotation: transform(AVIF_TRANSFORM_IROT, image.irot.angle),
            mirror: transform(AVIF_TRANSFORM_IMIR, image.imir.axis),
            icc: bytes(&image.icc),
            exif: bytes(&image.exif),
            xmp: bytes(&image.xmp),
            planes: [0, 1, 2, 3].map(|channel| plane(image, channel, rows)),
        }
    }
}

/// # Safety
///
/// As for [`look`].
unsafe fn plane(image: &avifImage, channel: c_int, rows: u32) -> Option<Plane> {
    // SAFETY: the caller guarantees it.
    unsafe {
        let start = avifImagePlane(image, channel);
        let width = avifImagePlaneWidth(image, channel) as usize;
        let height = avifImagePlaneHeight(image, channel);
        let row_bytes = avifImagePlaneRowBytes(image, channel) as usize;
        if start.is_null() || width == 0 || row_bytes == 0 {
            return None;
        }
        let mut samples = Vec::new();
        for y in 0..crate::plane_rows(height, image.height, rows) as usize {
            let row = start.add(y * row_bytes);
            if image.depth > 8 {
                samples.extend_from_slice(slice::from_raw_parts(row.cast::<u16>(), width));
            } else {
                samples.extend(
                    slice::from_raw_parts(row, width)
                        .iter()
                        .map(|&s| u16::from(s)),
                );
            }
        }
        Some(samples)
    }
}

/// An encoder of the original. The settings are fields.
pub struct Encoder(NonNull<avifEncoder>);

impl Encoder {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        // SAFETY: there are no requirements.
        Self(NonNull::new(unsafe { avifEncoderCreate() }).unwrap())
    }

    pub fn as_ptr(&self) -> *mut avifEncoder {
        self.0.as_ptr()
    }

    pub fn get(&mut self) -> &mut avifEncoder {
        // SAFETY: the encoder is valid, and only `self` owns it.
        unsafe { self.0.as_mut() }
    }

    /// The result and the message of the last function.
    pub fn check(&mut self, result: avifResult) -> crate::Outcome {
        crate::outcome(result, message(&self.get().diag))
    }

    pub fn set_option(&mut self, key: &CStr, value: Option<&CStr>) -> avifResult {
        let value = value.map_or(null(), CStr::as_ptr);
        // SAFETY: the pointers are valid.
        unsafe { avifEncoderSetCodecSpecificOption(self.as_ptr(), key.as_ptr(), value) }
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        // SAFETY: only `self` owns the encoder.
        unsafe { avifEncoderDestroy(self.0.as_ptr()) };
    }
}
