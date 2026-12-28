use ferrisma_responsive::{Core, Crop, Frame, Request};
use serde_json::json;

fn request() -> Request {
    serde_json::from_value(json!({
        "version":1, "image":"", "widths":[320], "formats":["webp"],
        "ratio":[4,3], "core":{"x":0.75,"y":0.5,"size":0.2}
    }))
    .unwrap()
}

#[test]
fn margin_is_a_preference_and_frame_takes_priority() {
    let mut r = request();
    // The core spans x=270..330, y=120..180. Default padding is 15% on each side.
    assert_eq!(
        r.resolve_crop(400, 300).unwrap(),
        Crop {
            left: 242,
            top: 107,
            width: 116,
            height: 87
        }
    );
    r.margin = Some(0.0);
    assert_eq!(
        r.resolve_crop(400, 300).unwrap(),
        Crop {
            left: 260,
            top: 120,
            width: 80,
            height: 60
        }
    );
    r.frame = Some(Frame {
        x: 0.,
        y: 0.,
        width: 0.25,
        height: 0.5,
    });
    // Move the preferred top-left frame just far enough to retain the whole subject.
    assert_eq!(
        r.resolve_crop(400, 300).unwrap(),
        Crop {
            left: 130,
            top: 30,
            width: 200,
            height: 150
        }
    );
}

#[test]
fn ratio_is_reduced_and_the_subject_is_never_clipped() {
    let mut r = request();
    r.ratio = Some([1600, 900]);
    r.core = None;
    assert_eq!(
        r.resolve_crop(400, 300).unwrap(),
        Crop {
            left: 0,
            top: 38,
            width: 400,
            height: 225
        }
    );
    r.core = Some(Core {
        x: 0.5,
        y: 0.5,
        size: 1.0,
    });
    assert!(r.resolve_crop(400, 300).is_err());
    r.core = Some(Core {
        x: 0.9,
        y: 0.9,
        size: 0.2,
    });
    let crop = r.resolve_crop(400, 300).unwrap();
    assert_eq!(crop.top + crop.height, 300);
    assert!(crop.left <= 330 && crop.left + crop.width >= 390);
}

#[test]
fn rejects_malformed_and_oversized_geometry() {
    let mut r = request();
    for (width, height) in [(0, 1), (10_000, 10_000), (u32::MAX, u32::MAX)] {
        assert!(r.resolve_crop(width, height).is_err());
    }
    for margin in [0.5, -0.01, f64::NAN, f64::INFINITY] {
        r.margin = Some(margin);
        assert!(r.resolve_crop(400, 300).is_err());
    }
    r.margin = None;
    r.frame = Some(Frame {
        x: 0.9,
        y: 0.,
        width: 0.2,
        height: 1.,
    });
    assert!(r.resolve_crop(400, 300).is_err());
    r.frame = None;
    for x in [0.01, f64::NAN, f64::INFINITY, 1.0] {
        r.core = Some(Core {
            x,
            y: 0.5,
            size: 0.2,
        });
        assert!(r.resolve_crop(400, 300).is_err());
    }
    r.core = None;
    r.ratio = Some([u32::MAX, 1]);
    assert!(r.resolve_crop(400, 300).is_err());
}

#[test]
fn explicit_rectangle_must_be_contained_and_unambiguous() {
    let mut r = request();
    let crop = Crop {
        left: 10,
        top: 20,
        width: 390,
        height: 280,
    };
    r.crop = Some(crop);
    assert!(r.resolve_crop(400, 300).is_err());
    r.core = None;
    r.ratio = None;
    assert_eq!(r.resolve_crop(400, 300).unwrap(), crop);
    for invalid in [
        Crop { left: 11, ..crop },
        Crop {
            top: u32::MAX,
            ..crop
        },
        Crop { width: 0, ..crop },
    ] {
        r.crop = Some(invalid);
        assert!(r.resolve_crop(400, 300).is_err());
    }
}

#[test]
fn decimal_edges_snap_only_within_roundoff() {
    let mut r = request();
    r.ratio = Some([1, 1]);
    r.margin = Some(0.0);
    for (x, left) in [(0.21, 0), (0.50, 116), (0.79, 232)] {
        r.core = Some(Core {
            x,
            y: 0.5,
            size: 0.56,
        });
        assert_eq!(
            r.resolve_crop(400, 300).unwrap(),
            Crop {
                left,
                top: 66,
                width: 168,
                height: 168
            }
        );
    }
    for x in [0.21 - 1e-10, 0.79 + 1e-10] {
        r.core = Some(Core {
            x,
            y: 0.5,
            size: 0.56,
        });
        assert!(r.resolve_crop(400, 300).is_err());
    }
    r.core = Some(Core {
        x: 0.5,
        y: 0.5,
        size: 0.560_001,
    });
    assert_eq!(r.resolve_crop(400, 300).unwrap().width, 170);
}

#[test]
fn fractional_frame_covers_both_rounded_edges() {
    let mut r = request();
    r.core = None;
    r.ratio = Some([1, 1]);
    r.frame = Some(Frame {
        x: 0.125,
        y: 0.125,
        width: 0.25,
        height: 0.25,
    });
    // Both axes span 2.5..7.5. Rounding just the length would lose a pixel.
    assert_eq!(
        r.resolve_crop(20, 20).unwrap(),
        Crop {
            left: 2,
            top: 2,
            width: 6,
            height: 6
        }
    );
}
