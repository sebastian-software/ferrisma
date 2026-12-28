use base64::{Engine as _, engine::general_purpose::STANDARD};
use ferrisma::pipeline::{ImageFormat, InspectionLimits, inspect};
use ferrisma_responsive::{Crop, Format, Response};
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Output, Stdio};

const ROTATED: &[u8] = include_bytes!("../../../tests/fixtures/orientation/jpeg-6.jpg");
// Two RGBA pixels, opaque white and transparent black.
const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAYAAAD0In+KAAAADklEQVR4nGP4DwQMQAAAGe8D/WzIlAgAAAAASUVORK5CYII=";

fn request() -> Value {
    json!({"version":1,"image":STANDARD.encode(ROTATED),"widths":[8],"formats":["webp"]})
}

fn run(json: &Value) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ferrisma-responsive"))
        .env_remove("FERRISMA_CACHE_DIR")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(json.to_string().as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn success(json: &Value) -> Response {
    let output = run(json);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    serde_json::from_slice(&output.stdout).unwrap()
}

fn failure(json: &Value, message: &str) {
    let output = run(json);
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.contains(message),
        "expected {message:?} in {stderr:?}"
    );
}

#[test]
fn actual_variants_are_upright_and_never_enlarged() {
    let mut json = request();
    json["widths"] = json!([640, 8, 8, 16, 200]);
    json["formats"] = json!(["jpeg", "webp"]);
    let response = success(&json);
    assert_eq!(response.version, 1);
    assert_eq!(
        response.crop,
        Crop {
            left: 0,
            top: 0,
            width: 16,
            height: 24
        }
    );
    assert_eq!(response.variants.len(), 4);
    for (variant, (format, width, height)) in response.variants.iter().zip([
        (Format::Jpeg, 8, 12),
        (Format::Jpeg, 16, 24),
        (Format::Webp, 8, 12),
        (Format::Webp, 16, 24),
    ]) {
        assert_eq!(
            (variant.format, variant.width, variant.height),
            (format, width, height)
        );
        assert!(!variant.cached);
        assert!(variant.discarded.iter().any(|entry| entry == "Exif"));
        let report = variant.report.as_ref().unwrap();
        assert!(report.peak_managed_bytes > 0);
        let bytes = STANDARD.decode(&variant.data).unwrap();
        let kind = if format == Format::Jpeg {
            ImageFormat::Jpeg
        } else {
            ImageFormat::WebP
        };
        let metadata = inspect(&bytes, kind, &InspectionLimits::default()).unwrap();
        assert_eq!(
            (metadata.stored_width, metadata.stored_height),
            (width, height)
        );
        assert_eq!((metadata.width, metadata.height), (width, height));
    }
}

#[test]
fn explicit_and_planned_crops_use_upright_coordinates() {
    let mut json = request();
    json["ratio"] = json!([1, 1]);
    let planned = success(&json);
    assert_eq!(
        planned.crop,
        Crop {
            left: 0,
            top: 4,
            width: 16,
            height: 16
        }
    );
    json.as_object_mut().unwrap().remove("ratio");
    json["crop"] = json!(planned.crop);
    let explicit = success(&json);
    assert_eq!(explicit.variants[0].data, planned.variants[0].data);

    // Bottom row of the upright image, outside the stored height.
    json["crop"] = json!({"left":0,"top":16,"width":16,"height":8});
    let variant = &success(&json).variants[0];
    assert_eq!((variant.width, variant.height), (8, 4));
    assert_ne!(variant.data, planned.variants[0].data);
}

#[test]
fn alpha_survives_webp_and_a_later_jpeg_failure_leaks_no_output() {
    let mut json = request();
    json["image"] = json!(PNG);
    let variant = &success(&json).variants[0];
    let webp = STANDARD.decode(&variant.data).unwrap();
    let meta = inspect(&webp, ImageFormat::WebP, &InspectionLimits::default()).unwrap();
    assert!(meta.has_alpha);
    json["formats"] = json!(["webp", "jpeg"]);
    failure(&json, "UnsupportedOutputAlpha");
    json["image"] = json!(variant.data);
    json["formats"] = json!(["webp"]);
    assert_eq!(success(&json).variants[0].width, 2);
}

#[test]
fn honors_icc_and_rejects_conflicting_signals_and_animation() {
    let mut json = request();
    json["image"] = json!(STANDARD.encode(include_bytes!(
        "../../../tests/fixtures/parity/gray-gray-icc.jpg"
    )));
    assert!(
        success(&json).variants[0]
            .discarded
            .iter()
            .any(|item| item == "IccProfile")
    );
    json["image"] = json!(STANDARD.encode(include_bytes!(
        "../../../tests/fixtures/parity/rgb-icc-cicp-p3.jpg"
    )));
    failure(&json, "CicpBesideIcc");
    json["image"] = json!(STANDARD.encode(include_bytes!(
        "../../../tests/fixtures/decoder-work/animated.webp"
    )));
    failure(&json, "Animation");
}

#[test]
fn validates_count_version_and_unknown_settings() {
    for (key, value, message) in [
        ("widths", json!([]), "widths"),
        ("widths", json!([0]), "widths"),
        ("widths", json!(vec![1; 13]), "widths"),
        ("formats", json!([]), "formats"),
        ("formats", json!(["jpeg", "jpeg"]), "formats"),
        ("formats", json!(["svg"]), "unknown variant"),
        ("version", json!(2), "version"),
        ("image", json!(""), "expected JPEG"),
        ("filepath", json!("test.jpg"), "unknown field"),
        ("ratio", json!([0, 2]), "positive ratio"),
    ] {
        let mut json = request();
        json[key] = value;
        failure(&json, message);
    }
}

#[test]
fn omitted_formats_mean_avif_even_when_the_encoder_is_unavailable() {
    let mut implicit = request();
    implicit.as_object_mut().unwrap().remove("formats");
    let mut explicit = request();
    explicit["formats"] = json!(["avif"]);
    assert_eq!(Format::default(), Format::Avif);
    for input in [implicit, explicit] {
        #[cfg(not(feature = "avif"))]
        failure(&input, "requires the avif feature");
        #[cfg(feature = "avif")]
        {
            let response = success(&input);
            assert_eq!(response.variants.len(), 1);
            let variant = &response.variants[0];
            let bytes = STANDARD.decode(&variant.data).unwrap();
            assert_eq!(
                (variant.format, variant.width, variant.height),
                (Format::Avif, 8, 12)
            );
            assert_eq!(bytes.get(4..12), Some(b"ftypavif".as_slice()));
        }
    }
}

#[test]
#[cfg(all(target_os = "linux", feature = "avif"))]
fn buffered_output_errors_are_reported() {
    // A small AVIF response stays in the stdout line buffer until flush.
    // The larger ICC-bearing WebP would exercise a direct write instead.
    let mut input = request();
    input.as_object_mut().unwrap().remove("formats");
    let sink = std::fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_ferrisma-responsive"))
        .env_remove("FERRISMA_CACHE_DIR")
        .stdin(Stdio::piped())
        .stdout(Stdio::from(sink))
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(!output.status.success());
    assert!(!output.stderr.is_empty());
}

#[test]
fn rejects_positional_requests_and_geometry() {
    let array = json!([
        1,
        STANDARD.encode(ROTATED),
        [8],
        ["webp"],
        null,
        null,
        null,
        null,
        null
    ]);
    assert!(!run(&array).status.success());
    for (field, array) in [
        ("core", json!([0.5, 0.5, 0.5])),
        ("frame", json!([0, 0, 1, 1])),
        ("crop", json!([0, 0, 16, 24])),
    ] {
        let mut input = request();
        input[field] = array;
        assert!(!run(&input).status.success(), "{field}");
    }
}
