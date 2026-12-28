use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

fn request() -> Value {
    json!({
        "version":1,
        "image":STANDARD.encode(include_bytes!("../../../tests/fixtures/orientation/jpeg-1.jpg")),
        "widths":[8],
        "formats":["webp"]
    })
}

fn invoke(dir: Option<&Path>, request: &Value) -> std::process::Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ferrisma-responsive"));
    cmd.env_remove("FERRISMA_CACHE_DIR");
    if let Some(dir) = dir {
        cmd.env("FERRISMA_CACHE_DIR", dir);
    }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(request).unwrap())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn run(dir: Option<&Path>, request: &Value) -> Value {
    let output = invoke(dir, request);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice::<Value>(&output.stdout).unwrap()["variants"].take()
}

#[test]
fn caches_resolved_variants_across_processes_independently() {
    let temp = tempfile::tempdir().unwrap();
    let dir = Some(temp.path());
    let mut r = request();
    let cold = run(dir, &r);
    assert_eq!(cold[0]["cached"], false);
    assert_eq!(cold, run(None, &r));
    r["widths"] = json!([8, 12]);
    let mut warm = run(dir, &r);
    assert_eq!(warm[0]["cached"], true);
    warm[0]["cached"] = json!(false);
    assert_eq!(cold[0], warm[0]);
    assert_eq!(warm[1]["cached"], false);
    r["formats"] = json!(["jpeg", "webp"]);
    r["widths"] = json!([8]);
    let both = run(dir, &r);
    assert_eq!(both[0]["cached"], false);
    assert_eq!(both[1]["cached"], true);

    r["crop"] = json!({"left":0,"top":0,"width":12,"height":8});
    let fresh = run(dir, &r);
    assert_eq!(fresh[1]["cached"], false);
    assert_eq!(run(dir, &r)[1]["cached"], true);
    r["crop"]["left"] = json!(1);
    assert_eq!(run(dir, &r)[1]["cached"], false);
    r["image"] = json!(STANDARD.encode(include_bytes!(
        "../../../tests/fixtures/orientation/jpeg-2.jpg"
    )));
    assert_eq!(run(dir, &r)[1]["cached"], false);
}

#[test]
fn repairs_truncated_corrupt_and_misplaced_records() {
    let temp = tempfile::tempdir().unwrap();
    let dir = Some(temp.path());
    let r = request();
    let cold = run(dir, &r);
    let entries = temp.path().join("responsive-v1");
    let file = std::fs::read_dir(&entries)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let mut changed = r.clone();
    changed["widths"] = json!([9]);
    run(dir, &changed);
    let other = std::fs::read_dir(&entries)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p != &file)
        .unwrap();
    let mut corrupted = std::fs::read(&file).unwrap();
    *corrupted.last_mut().unwrap() ^= 1;
    for bytes in [vec![1, 2], corrupted, std::fs::read(&other).unwrap()] {
        std::fs::write(&file, bytes).unwrap();
        assert_eq!(run(dir, &r), cold);
        assert_eq!(run(dir, &r)[0]["cached"], true);
    }
}

#[test]
fn concurrent_writers_leave_one_complete_entry() {
    let temp = tempfile::tempdir().unwrap();
    let cold = run(None, &request());
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                let mut v = run(Some(temp.path()), &request());
                v[0]["cached"] = json!(false);
                assert_eq!(v, cold);
            });
        }
    });
    assert_eq!(run(Some(temp.path()), &request())[0]["cached"], true);
    assert_eq!(
        std::fs::read_dir(temp.path().join("responsive-v1"))
            .unwrap()
            .count(),
        1
    );
}

#[test]
fn refuses_a_relative_cache_or_invalid_request_without_writing() {
    let temp = tempfile::tempdir().unwrap();
    let output = invoke(Some(Path::new("relative")), &request());
    assert!(!output.status.success() && output.stdout.is_empty());
    let mut bad = request();
    bad["widths"] = json!([0]);
    assert!(!invoke(Some(temp.path()), &bad).status.success());
    assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 0);
}

#[test]
#[cfg(unix)]
fn refuses_linked_cache_directories_and_entries() {
    use std::os::unix::fs::symlink;
    let temp = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let dir = Some(temp.path());
    let entries = temp.path().join("responsive-v1");
    symlink(outside.path(), &entries).unwrap();
    let denied = invoke(dir, &request());
    assert!(!denied.status.success() && denied.stdout.is_empty());
    assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);

    std::fs::remove_file(&entries).unwrap();
    run(dir, &request());
    let path = std::fs::read_dir(&entries)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let original = outside.path().join("record");
    std::fs::rename(&path, &original).unwrap();
    symlink(&original, &path).unwrap();
    let denied = invoke(dir, &request());
    assert!(!denied.status.success() && denied.stdout.is_empty());
    assert!(path.is_symlink());
}

#[cfg(feature = "avif")]
#[test]
fn implicit_avif_reuses_explicit_avif_but_not_webp() {
    let temp = tempfile::tempdir().unwrap();
    let dir = Some(temp.path());
    let mut r = request();
    let webp = run(dir, &r);
    assert_eq!(webp[0]["format"], "webp");
    r.as_object_mut().unwrap().remove("formats");
    let cold = run(dir, &r);
    assert_eq!(cold[0]["format"], "avif");
    assert_eq!(cold[0]["cached"], false);
    r["formats"] = json!(["avif", "webp"]);
    let warm = run(dir, &r);
    assert_eq!(warm[0]["cached"], true);
    assert_eq!(warm[0]["data"], cold[0]["data"]);
    assert_eq!(warm[1]["cached"], true);
    assert_eq!(warm[1]["data"], webp[0]["data"]);
}
