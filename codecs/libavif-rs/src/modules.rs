// Each configuration-specific variant keeps the C preprocessing of its features.
pub mod alpha;

#[cfg_attr(all(not(feature = "mini"), not(feature = "extended-pixi"), feature = "avm"), path = "variants/avm/avif.rs")]
#[cfg_attr(all(feature = "mini", not(feature = "extended-pixi"), feature = "avm"), path = "variants/mini-avm/avif.rs")]
#[cfg_attr(all(not(feature = "mini"), feature = "extended-pixi", feature = "avm"), path = "variants/extended-pixi-avm/avif.rs")]
#[cfg_attr(all(feature = "mini", feature = "extended-pixi", feature = "avm"), path = "variants/mini-extended-pixi-avm/avif.rs")]
pub mod avif;

pub mod colr;

pub mod colrconvert;

pub mod diag;

#[cfg_attr(all(feature = "mini", not(feature = "extended-pixi"), not(feature = "avm")), path = "variants/mini/exif.rs")]
#[cfg_attr(all(feature = "mini", feature = "extended-pixi", not(feature = "avm")), path = "variants/mini-extended-pixi/exif.rs")]
#[cfg_attr(all(feature = "mini", not(feature = "extended-pixi"), feature = "avm"), path = "variants/mini-avm/exif.rs")]
#[cfg_attr(all(feature = "mini", feature = "extended-pixi", feature = "avm"), path = "variants/mini-extended-pixi-avm/exif.rs")]
pub mod exif;

pub mod gainmap;

pub mod io;

pub mod mem;

#[cfg_attr(all(not(feature = "mini"), not(feature = "extended-pixi"), feature = "avm"), path = "variants/avm/obu.rs")]
#[cfg_attr(all(feature = "mini", not(feature = "extended-pixi"), feature = "avm"), path = "variants/mini-avm/obu.rs")]
#[cfg_attr(all(not(feature = "mini"), feature = "extended-pixi", feature = "avm"), path = "variants/extended-pixi-avm/obu.rs")]
#[cfg_attr(all(feature = "mini", feature = "extended-pixi", feature = "avm"), path = "variants/mini-extended-pixi-avm/obu.rs")]
pub mod obu;

pub mod properties;

pub mod rawdata;

#[cfg(all(feature = "mini", not(feature = "extended-pixi"), not(feature = "avm")))]
pub mod read {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/variants/mini/read.rs"));
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/read_sample_access.rs"));
}

#[cfg(all(not(feature = "mini"), feature = "extended-pixi", not(feature = "avm")))]
pub mod read {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/variants/extended-pixi/read.rs"));
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/read_sample_access.rs"));
}

#[cfg(all(feature = "mini", feature = "extended-pixi", not(feature = "avm")))]
pub mod read {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/variants/mini-extended-pixi/read.rs"));
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/read_sample_access.rs"));
}

#[cfg(all(not(feature = "mini"), not(feature = "extended-pixi"), feature = "avm"))]
pub mod read {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/variants/avm/read.rs"));
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/read_sample_access.rs"));
}

#[cfg(all(feature = "mini", not(feature = "extended-pixi"), feature = "avm"))]
pub mod read {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/variants/mini-avm/read.rs"));
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/read_sample_access.rs"));
}

#[cfg(all(not(feature = "mini"), feature = "extended-pixi", feature = "avm"))]
pub mod read {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/variants/extended-pixi-avm/read.rs"));
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/read_sample_access.rs"));
}

#[cfg(all(feature = "mini", feature = "extended-pixi", feature = "avm"))]
pub mod read {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/variants/mini-extended-pixi-avm/read.rs"));
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/read_sample_access.rs"));
}

#[cfg(not(any(all(feature = "mini", not(feature = "extended-pixi"), not(feature = "avm")), all(not(feature = "mini"), feature = "extended-pixi", not(feature = "avm")), all(feature = "mini", feature = "extended-pixi", not(feature = "avm")), all(not(feature = "mini"), not(feature = "extended-pixi"), feature = "avm"), all(feature = "mini", not(feature = "extended-pixi"), feature = "avm"), all(not(feature = "mini"), feature = "extended-pixi", feature = "avm"), all(feature = "mini", feature = "extended-pixi", feature = "avm"))))]
pub mod read {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/read.rs"));
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/read_sample_access.rs"));
}

pub mod reformat;

pub mod reformat_libsharpyuv;

#[cfg_attr(feature = "libyuv", path = "variants/libyuv/reformat_libyuv.rs")]
pub mod reformat_libyuv;

pub mod sampletransform;

#[cfg_attr(feature = "libyuv", path = "variants/libyuv/scale.rs")]
pub mod scale;

pub mod stream;

pub mod utils;

#[cfg_attr(all(feature = "mini", not(feature = "extended-pixi"), not(feature = "avm")), path = "variants/mini/write.rs")]
#[cfg_attr(all(not(feature = "mini"), feature = "extended-pixi", not(feature = "avm")), path = "variants/extended-pixi/write.rs")]
#[cfg_attr(all(feature = "mini", feature = "extended-pixi", not(feature = "avm")), path = "variants/mini-extended-pixi/write.rs")]
#[cfg_attr(all(not(feature = "mini"), not(feature = "extended-pixi"), feature = "avm"), path = "variants/avm/write.rs")]
#[cfg_attr(all(feature = "mini", not(feature = "extended-pixi"), feature = "avm"), path = "variants/mini-avm/write.rs")]
#[cfg_attr(all(not(feature = "mini"), feature = "extended-pixi", feature = "avm"), path = "variants/extended-pixi-avm/write.rs")]
#[cfg_attr(all(feature = "mini", feature = "extended-pixi", feature = "avm"), path = "variants/mini-extended-pixi-avm/write.rs")]
pub mod write;

pub mod codec_dav1d;

pub mod codec_aom;

#[cfg(not(feature = "libyuv"))]
pub mod libyuv {
    pub mod scale;
    pub mod scale_common;
    pub mod scale_any;
    pub mod row_common;
    pub mod planar_functions;
}
#[cfg(feature = "libgav1")]
pub mod codec_libgav1;
#[cfg(feature = "rav1e")]
pub mod codec_rav1e;
#[cfg(feature = "svt")]
pub mod codec_svt;
#[cfg(feature = "avm")]
pub mod codec_avm;
