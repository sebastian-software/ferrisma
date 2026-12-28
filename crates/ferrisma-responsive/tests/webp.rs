use base64::{Engine as _, engine::general_purpose::STANDARD};
use ferrisma::pipeline::{
    self, ImageFormat, InputProfilePolicy, OutputFormat, OutputGeometry, OutputSettings,
    TransformOptions, WebpLossy, WebpOptions,
};
use ferrisma_responsive::{Request, render_cached};
use serde_json::{Value, json};

const PHOTO: &[u8] = include_bytes!("../../../tests/fixtures/decoder-work/paris-420.jpg");

fn request() -> Value {
    json!({
        "version": 1, "image": STANDARD.encode(PHOTO), "formats": ["webp"], "widths": [100]
    })
}

#[test]
fn webp_width_matches_engine_controls_and_the_original_default() {
    let dir = tempfile::tempdir().unwrap();
    let mut request = request();
    for (settings, output) in [
        (None, OutputSettings::default_for(OutputFormat::WebP)),
        (
            Some(json!({"method":2,"quality":76})),
            OutputSettings::WebP(WebpOptions::Lossy(
                WebpLossy::default().with_method(2).with_quality(76.0),
            )),
        ),
        (
            Some(json!({"method":0,"quality":1})),
            OutputSettings::WebP(WebpOptions::Lossy(
                WebpLossy::default().with_method(0).with_quality(1.0),
            )),
        ),
        (
            Some(json!({"method":6,"quality":100})),
            OutputSettings::WebP(WebpOptions::Lossy(
                WebpLossy::default().with_method(6).with_quality(100.0),
            )),
        ),
    ] {
        if let Some(settings) = settings {
            request["webp"] = settings;
        }
        let response =
            render_cached(serde_json::from_value(request.clone()).unwrap(), dir.path()).unwrap();
        let options = TransformOptions::new(OutputGeometry::Exact {
            width: 100,
            height: 75,
        })
        .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
        .with_output(output);
        let expected = pipeline::transcode(PHOTO, ImageFormat::Jpeg, &options).unwrap();
        assert_eq!(response.variants[0].data, STANDARD.encode(expected.bytes));
        assert!(!response.variants[0].cached);
    }
}

#[test]
fn cache_distinguishes_method_and_quality_for_webp_only() {
    let dir = tempfile::tempdir().unwrap();
    let render = |webp: Option<Value>| {
        let mut r = request();
        r["widths"] = json!([50, 100]);
        r["formats"] = json!(["jpeg", "webp"]);
        if let Some(settings) = webp {
            r["webp"] = settings;
        }
        render_cached(serde_json::from_value(r).unwrap(), dir.path())
            .unwrap()
            .variants
    };
    let original = render(None);
    assert!(original.iter().all(|v| !v.cached));
    let mut previews = Vec::new();
    for (settings, hit) in [
        (json!({}), true),
        (json!({"quality":75,"method":4}), true),
        (json!({"method":2}), false),
        (json!({"method":2,"quality":75}), true),
        (json!({"quality":76}), false),
        (json!({"method":2,"quality":76}), false),
        (json!({"quality":76,"method":2}), true),
    ] {
        let variants = render(Some(settings));
        for (index, variant) in variants.iter().enumerate() {
            if index < 2 {
                assert!(variant.cached);
                assert_eq!(variant.data, original[index].data);
            } else {
                assert_eq!(variant.cached, hit);
                if !hit {
                    assert_ne!(variant.data, original[index].data);
                    previews.push(variant.data.clone());
                }
            }
        }
    }
    let published = render(None);
    for (before, after) in original.iter().zip(published) {
        assert!(after.cached);
        assert_eq!(after.data, before.data);
        assert!(!previews.contains(&after.data));
    }
}

#[test]
fn refuse_malformed_and_irrelevant_settings_before_creating_a_cache() {
    let dir = tempfile::tempdir().unwrap();
    for bad in [
        json!(null),
        json!([]),
        json!([2, 76]),
        json!("preview"),
        json!({"quailty":76}),
        json!({"quality":null}),
        json!({"quality":"76"}),
        json!({"method":null}),
        json!({"method":-1}),
        json!({"method":2.5}),
        json!({"method":7}),
        json!({"quality":0}),
        json!({"quality":101}),
    ] {
        let mut r = request();
        r["webp"] = bad;
        if let Ok(parsed) = serde_json::from_value::<Request>(r) {
            assert!(render_cached(parsed, dir.path()).is_err());
        }
    }
    for formats in [None, Some(json!(["jpeg"])), Some(json!(["avif"]))] {
        let mut r = request();
        r.as_object_mut().unwrap().remove("formats");
        if let Some(formats) = formats {
            r["formats"] = formats;
        }
        r["webp"] = json!({"method":2});
        let err = render_cached(serde_json::from_value(r).unwrap(), dir.path()).unwrap_err();
        assert!(err.to_string().contains("require webp"));
    }
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}
