pub mod alpha;
pub mod avif;
pub mod colr;
pub mod colrconvert;
pub mod diag;
pub mod exif;
pub mod gainmap;
pub mod io;
pub mod mem;
pub mod obu;
pub mod properties;
pub mod rawdata;
pub mod read {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/read.rs"));
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/read_sample_access.rs"));
}
pub mod reformat;
pub mod reformat_libsharpyuv;
pub mod reformat_libyuv;
pub mod sampletransform;
pub mod scale;
pub mod stream;
pub mod types;
pub mod utils;
pub mod write;

pub mod codec_aom;
pub mod codec_dav1d;

/// The scalar libyuv subset that libavif bundles for scaling.
pub mod libyuv {
    pub mod planar_functions;
    pub mod row_common;
    pub mod scale;
    pub mod scale_any;
    pub mod scale_common;
}
