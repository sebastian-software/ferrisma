// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.
// Public encoder histories against the original public C API of the complete
// archive: object lifecycle, option and metadata setters, frame and box
// queueing, ProcessOutput and the buffer-mode output wrapper. A history whose
// Rust run returns an admission result compares exactly up to that call, and
// the original's own state must show that it enters the excluded branch there
// (ADR 0001); such histories are reported separately and are not parity.
#[path = "../support/encoder_public.rs"]
pub(crate) mod driver;

pub(super) fn handles(kind: &str) -> bool {
    kind == "epub-wrap" || kind == "epub-rect" || encoder_container::handles(kind)
}

pub(super) fn observe(kind: &str, args: &mut std::str::SplitWhitespace<'_>) -> String {
    if encoder_container::handles(kind) {
        return encoder_container::observe(kind, args); // encoder container
    }
    if kind == "epub-rect" {
        return driver::observe_rect(args); // encoder streaming
    }
    driver::observe_wrapper(args)
}

/// Retains a family's requests for review when JXL_ENCODER_PUBLIC_CAPTURE
/// names a directory.
fn capture(family: &str, requests: &[String]) {
    if let Some(path) = std::env::var_os("JXL_ENCODER_PUBLIC_CAPTURE") {
        let path = std::path::PathBuf::from(path);
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(
            path.join(format!("{family}.requests")),
            requests.join("\n") + "\n",
        )
        .unwrap();
    }
}

/// Compares one family of epub-run histories with the original.
pub(super) fn compare(family: &str, requests: Vec<String>) {
    compare_counted(family, requests);
}

/// [`compare`], returning the number of exactly matched histories.
fn compare_counted(family: &str, requests: Vec<String>) -> usize {
    compare_counted_with(family, requests, None)
}

/// The original's observations of epub-run histories.
pub(super) struct Originals {
    runs: Vec<String>,
}

fn original_runs_and_probes(requests: &[String]) -> Originals {
    for request in requests {
        assert!(
            request.starts_with("epub-run "),
            "an epub-run history: {request}"
        );
    }
    let runs = super::original_observations(requests);
    Originals { runs }
}

// encoder runners: the gate of encoder step 13 (issue #106).
/// The runner configurations of the gate: the thread runner and the
/// resizable runner at 1, 2, 4 and 8 threads (the `@` operation of the
/// drivers).
pub(crate) const RUNNERS: [&str; 8] = ["@t1", "@t2", "@t4", "@t8", "@r1", "@r2", "@r4", "@r8"];

/// The gate a family's test runs under: its runner configurations and the
/// number of histories it has repeated with them so far.
struct RunnerGate {
    runners: &'static [&'static str],
    histories: usize,
}

thread_local! {
    static RUNNER_GATE: std::cell::RefCell<Option<RunnerGate>> =
        const { std::cell::RefCell::new(None) };
}

/// Runs a family's test as its runner gate: every history that
/// [`compare_counted_with`] compares on this thread is repeated with each of
/// `runners`, on the original and on the port, and must give the original's
/// runner-free observation (see [`compare_with_runners`]). The family's own
/// assertions (every history exact, the original encodes it) hold as in the
/// plain test.
pub(crate) fn runner_gate(runners: &'static [&'static str], family_test: impl FnOnce()) {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            RUNNER_GATE.with(|gate| *gate.borrow_mut() = None);
        }
    }
    RUNNER_GATE.with(|gate| {
        *gate.borrow_mut() = Some(RunnerGate {
            runners,
            histories: 0,
        });
    });
    let _reset = Reset;
    family_test();
    let histories = RUNNER_GATE.with(|gate| gate.borrow().as_ref().map_or(0, |g| g.histories));
    assert!(
        histories > 0,
        "the family repeats at least one history with the runners"
    );
}

/// One runner gate test per listed family test, under the same name in a
/// `runners` module: `runner_gates! { name; ... }` inside `mod runners`.
macro_rules! runner_gates {
    ($($name:ident;)*) => {
        $(
            #[test]
            fn $name() {
                crate::encoder_public::runner_gate(&crate::encoder_public::RUNNERS, super::$name);
            }
        )*
    };
}

/// The gate repeats histories with the default memory manager and no runner
/// operation of their own. A custom allocator would observe the new pool
/// allocation, which belongs to the separate allocator-history gate.
fn runner_eligible(request: &str) -> bool {
    let mut fields = request.split_whitespace();
    fields.next() == Some("epub-run")
        && fields.next() == Some("0")
        && fields.nth(1).is_some()
        && !request
            .split_whitespace()
            .skip(3)
            .any(|op| op.starts_with('@'))
}

/// The history with the runner operation first.
fn with_runner(request: &str, runner: &str) -> String {
    let mut fields = request.splitn(4, ' ');
    let (command, manager, fail, ops) = (
        fields.next().unwrap(),
        fields.next().unwrap(),
        fields.next().unwrap(),
        fields.next().unwrap(),
    );
    format!("{command} {manager} {fail} {runner} {ops}")
}

/// Expand the lossless run-length encoding from `driver::compress` /
/// `encoder_streaming::Compress` back into individual `Source` callback tokens.
///
/// Every `Source` event starts with an ASCII letter (`F`, `E*`, `c*`, `e*`,
/// `R*`), whereas commas inside an event (`c<x>,<y>,<xs>,<ys>`) are always
/// followed by an ASCII digit, so `[a,b]*k` units split unambiguously.
fn expand_source_events(compressed: &str) -> Vec<&str> {
    if compressed == "-" {
        return Vec::new();
    }
    let mut events = Vec::new();
    for part in compressed.split('.') {
        if let Some(rest) = part.strip_prefix('[') {
            let (inner, count) = rest
                .rsplit_once("]*")
                .expect("valid repeated source event group");
            let k: usize = count.parse().expect("repeat count");
            let mut unit = Vec::new();
            let bytes = inner.as_bytes();
            let mut start = 0;
            for (idx, &b) in bytes.iter().enumerate() {
                if b == b','
                    && bytes
                        .get(idx + 1)
                        .is_some_and(|next| !next.is_ascii_digit())
                {
                    unit.push(&inner[start..idx]);
                    start = idx + 1;
                }
            }
            unit.push(&inner[start..]);
            for _ in 0..k {
                events.extend_from_slice(&unit);
            }
        } else if let Some((item, count)) = part.rsplit_once('*') {
            let k: usize = count.parse().expect("repeat count");
            for _ in 0..k {
                events.push(item);
            }
        } else {
            events.push(part);
        }
    }
    events
}

/// Normalize a `c:<status>;<events>/<error>` observation token for parallel
/// runner comparison: worker threads may invoke `JxlChunkedFrameInputSource`
/// tile requests and releases in arbitrary order, while the status, error, and
/// exact multiset of callbacks must match the serial run.
fn normalize_chunked_source_token(token: &str) -> Option<String> {
    let body = token.strip_prefix("c:")?;
    let (status, rest) = body.split_once(';')?;
    let (events, error) = rest.split_once('/')?;
    let mut expanded = expand_source_events(events);
    expanded.sort_unstable();
    let canonical = if expanded.is_empty() {
        "-".to_string()
    } else {
        expanded.join(".")
    };
    Some(format!("c:{status};{canonical}/{error}"))
}

/// Normalize all `c:` callback logs in a serial baseline history for multiset
/// comparison against parallel runner histories.
fn normalize_runner_baseline(history: &str) -> String {
    let mut out = String::with_capacity(history.len());
    for (idx, token) in history.split(' ').enumerate() {
        if idx > 0 {
            out.push(' ');
        }
        if let Some(norm) = normalize_chunked_source_token(token) {
            out.push_str(&norm);
        } else {
            out.push_str(token);
        }
    }
    out
}

/// Compare the state checkpoint with the serial run after verifying that its
/// runner bit tracks the successful setter and any subsequent reset.
fn without_runner_state(history: &str, request: &str) -> String {
    // The comma-separated scalars at the start of State() in both observers.
    const THREAD_POOL_FIELD: usize = 14;

    let mut tokens = history.split(' ');
    assert_eq!(
        tokens.next(),
        Some("create:1"),
        "the encoder exists: {request}"
    );
    assert_eq!(tokens.next(), Some("@:0/0"), "the runner is set: {request}");
    let mut normalized = String::from("create:1");
    let mut runner_set = true;
    for token in tokens {
        normalized.push(' ');
        if token.starts_with("x:0/") {
            runner_set = false;
        }
        if let Some(norm) = normalize_chunked_source_token(token) {
            normalized.push_str(&norm);
            continue;
        }
        let Some(state) = token.strip_prefix("S:0;") else {
            normalized.push_str(token);
            continue;
        };
        let (scalars, remaining) = state.split_once(';').expect("state checkpoint scalars");
        let mut fields: Vec<&str> = scalars.split(',').collect();
        assert_eq!(
            fields[THREAD_POOL_FIELD],
            if runner_set { "1" } else { "0" },
            "state checkpoint runner bit: {request}"
        );
        fields[THREAD_POOL_FIELD] = "0";
        normalized.push_str("S:0;");
        normalized.push_str(&fields.join(","));
        normalized.push(';');
        normalized.push_str(remaining);
    }
    normalized
}

#[test]
fn chunked_source_event_normalization_matches_parallel_interleaving() {
    let serial = "c:0;F.[c0,0,256,256,Rc0]*2.c256,0,1,256.Rc768.c0,256,256,3.Rc197376.c256,256,1,3.Rc198144/0";
    let parallel = "c:0;F.c0,0,256,256.Rc0.c0,0,256,256.c256,0,1,256.Rc768.c0,256,256,3.Rc197376.c256,256,1,3.Rc198144.Rc0/0";
    assert_eq!(
        normalize_chunked_source_token(serial),
        normalize_chunked_source_token(parallel)
    );
    assert_eq!(
        normalize_chunked_source_token("c:0;-/0"),
        Some("c:0;-/0".to_string())
    );
    let missing_release = "c:0;F.c0,0,256,256.Rc0.c0,0,256,256.c256,0,1,256.Rc768.c0,256,256,3.Rc197376.c256,256,1,3.Rc198144/0";
    assert_ne!(
        normalize_chunked_source_token(serial),
        normalize_chunked_source_token(missing_release)
    );

    // Exercise the multi-group fast-lossless chunked-input path under parallel
    // runners directly through the Rust driver to verify `Source`'s mutex
    // prevents data races and that `without_runner_state` matches the serial
    // baseline regardless of worker callback interleaving.
    let base_req = "epub-run 0 0 Bw:257,h:259,orig:1 G0 s- y0,1 o0,0,1 o0,34,2 o0,40,0 o0,38,0 \
                    w0,0,0,0 c0,1,3,2,0,0,3,257,259,0,0,2,0 r";
    let run_rust = |req: &str| {
        let mut args = req.split_whitespace();
        assert_eq!(args.next(), Some("epub-run"));
        driver::observe(&mut args).text
    };
    let base_norm = normalize_runner_baseline(&run_rust(base_req));
    for runner in ["@t2", "@t4", "@t8", "@r4", "@r8"] {
        let req = with_runner(base_req, runner);
        for _ in 0..3 {
            let observed = run_rust(&req);
            assert_eq!(
                without_runner_state(&observed, &req),
                base_norm,
                "parallel chunked fast-lossless diverged for {req}"
            );
        }
    }
}

/// The gate of encoder step 13 for one family: every eligible history
/// ([`runner_eligible`]) is repeated with each runner configuration, on the
/// original (the pinned reference with its own thread and resizable runners)
/// and on the port (with the translated runners), and both observations
/// must equal the original's runner-free observation token for token, apart
/// from the runner operation's own result, the checked runner bit in state
/// observations, and parallel callback interleaving order in `c:` chunked
/// source logs (whose multiset must still match). A history whose Rust run
/// returns an admission result compares up to that call, as in the plain
/// comparison, and is not counted as exact. Histories that are not eligible
/// take the plain comparison. Returns the number of exact histories, as the
/// plain comparison does.
pub(super) fn compare_with_runners(
    family: &str,
    requests: Vec<String>,
    originals: Option<Originals>,
    runners: &'static [&'static str],
) -> usize {
    let Originals { runs } = originals.unwrap_or_else(|| original_runs_and_probes(&requests));
    let mut plain = (Vec::new(), Vec::new());
    let mut repeated = Vec::new();
    for (request, run) in requests.into_iter().zip(runs) {
        if runner_eligible(&request) {
            repeated.push((request, run));
        } else {
            plain.0.push(request);
            plain.1.push(run);
        }
    }
    let mut exact = 0;
    if !plain.0.is_empty() {
        exact += compare_counted_plain(family, plain.0, Some(Originals { runs: plain.1 }));
    }
    // A batch without an eligible history sends the original nothing: an
    // empty request list would reach it as one empty line.
    if repeated.is_empty() {
        return exact;
    }
    // Compare one history at a time so large lossless/VarDCT gates do not keep
    // all histories x all runners in memory at once on 16 GiB hosted runners.
    for (request, base) in &repeated {
        let base_norm = normalize_runner_baseline(base);
        let runner_requests: Vec<String> = runners
            .iter()
            .map(|runner| with_runner(request, runner))
            .collect();
        // The original and the Rust runs are independent and run concurrently.
        let (cpp, rust) = std::thread::scope(|scope| {
            let cpp = scope
                .spawn(|| super::program_observations(&super::oracle_path(), &runner_requests));
            let rust: Vec<_> = runner_requests
                .iter()
                .map(|runner_request| {
                    let mut args = runner_request.split_whitespace();
                    assert_eq!(args.next(), Some("epub-run"));
                    driver::observe(&mut args)
                })
                .collect();
            (cpp.join().expect("the original"), rust)
        });
        assert_eq!(
            cpp.len(),
            runner_requests.len(),
            "one original observation per runner history"
        );
        for ((runner_request, cpp), rust) in runner_requests.iter().zip(cpp).zip(rust) {
            assert_eq!(
                without_runner_state(&cpp, runner_request),
                base_norm,
                "the runner changes the original's history: {runner_request}"
            );
            let text = without_runner_state(&rust.text, runner_request);
            assert_eq!(
                text, base_norm,
                "the Rust history with the runner differs from the original's \
                 runner-free history: {runner_request}"
            );
        }
        exact += 1;
    }
    RUNNER_GATE.with(|gate| {
        if let Some(gate) = gate.borrow_mut().as_mut() {
            gate.histories += repeated.len();
        }
    });
    println!(
        "{family} with runners {runners:?}: {} histories repeated with every runner on the \
         original and on the port, all equal to the original's runner-free history",
        repeated.len()
    );
    exact
}
// end encoder runners

/// [`compare_counted`] with the original's observations of `requests` when
/// the caller already has them (a family that first checks that the original
/// encodes every history), so that no history runs twice. Under
/// [`runner_gate`] the histories are repeated with the gate's runners.
fn compare_counted_with(
    family: &str,
    requests: Vec<String>,
    originals: Option<Originals>,
) -> usize {
    // encoder runners
    let runners = RUNNER_GATE.with(|gate| gate.borrow().as_ref().map(|gate| gate.runners));
    if let Some(runners) = runners {
        capture(&format!("{family}-runners"), &requests);
        return compare_with_runners(family, requests, originals, runners);
    }
    // end encoder runners
    compare_counted_plain(family, requests, originals)
}

/// The comparison of [`compare_counted_with`] without a runner. The original
/// and the Rust runs are independent processes and run concurrently; every
/// comparison below is the same, in the same order.
fn compare_counted_plain(
    family: &str,
    requests: Vec<String>,
    originals: Option<Originals>,
) -> usize {
    capture(family, &requests);
    let (Originals { runs: originals }, runs) = std::thread::scope(|scope| {
        let originals = match originals {
            Some(originals) => Ok(originals),
            None => Err(scope.spawn(|| original_runs_and_probes(&requests))),
        };
        let runs: Vec<_> = requests
            .iter()
            .map(|request| {
                let mut args = request.split_whitespace();
                assert_eq!(args.next(), Some("epub-run"));
                driver::observe(&mut args)
            })
            .collect();
        let originals = originals.unwrap_or_else(|thread| thread.join().expect("the original"));
        (originals, runs)
    });
    assert_eq!(
        originals.len(),
        requests.len(),
        "one original observation per history"
    );
    for ((request, cpp), rust) in requests.iter().zip(&originals).zip(runs) {
        assert_eq!(&rust.text, cpp, "request: {request}");
    }
    println!(
        "{family}: {} C++/Rust histories matched exactly",
        requests.len()
    );
    requests.len()
}

pub(super) fn run(mm: u32, fail: usize, script: &str) -> String {
    format!("epub-run {mm} {fail} {script}")
}

pub(super) fn bits(value: f32) -> u32 {
    value.to_bits()
}

const RGB8: &str = "Bw:8,h:8";

#[test]
fn public_encoder_lifecycle_and_allocation_failures_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let scripts = [
        "V e x e S",
        "s- s- s0 S x S s- S",
        "X O45786966,10,0 O786d6c20,0,1 S x S",
        "Bw:8,h:8 G0 s- a0,3,2,0,0,192 S x S Bw:4,h:4 G0 s- a0,3,2,0,0,48 S",
        "s- Bw:8,h:8 s0 o1,0,3 S x e S",
        "Bw:8,h:0 e x e S",
        "I0 I1 I2 I4 I15 I16 I31 T0 T1",
        "M S x S",
    ];
    let mut requests = Vec::new();
    for mm in 0..3 {
        for script in scripts {
            requests.push(run(mm, 0, script));
        }
    }
    // Each manager allocation of one history fails in turn: the encoder, two
    // frame settings, boxes, queued frames and settings after Reset.
    let failing = "s- s- X O45786966,4,0 Bw:8,h:8 G0 a0,3,2,0,0,192 O786d6c20,3,0 \
                   a0,3,2,0,0,192 S x S s- S";
    for fail in 1..=10 {
        requests.push(run(1, fail, failing));
        requests.push(run(2, fail, failing));
    }
    compare("lifecycle", requests);
}

#[test]
fn public_encoder_basic_info_validation_matches_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let nan = f32::NAN.to_bits();
    let infos = [
        String::new(),
        "w:1,h:1".into(),
        "w:0".into(),
        "h:0".into(),
        "w:262144,h:1".into(),
        "w:262145,h:1".into(),
        "w:16384,h:16385".into(),
        "w:1073741824,h:1".into(),
        "w:1073741825,h:1".into(),
        "w:1048576,h:1048577".into(),
        "w:4294967295,h:1".into(),
        "bits:0".into(),
        "bits:1".into(),
        "bits:12".into(),
        "bits:13".into(),
        "bits:24".into(),
        "bits:25".into(),
        "bits:16,exp:5".into(),
        "bits:32,exp:8".into(),
        "bits:33,exp:8".into(),
        "bits:7,exp:5".into(),
        "bits:8,exp:5".into(),
        "bits:12,exp:9".into(),
        "bits:3,exp:1".into(),
        "bits:2,exp:1".into(),
        "ix:8,iy:8".into(),
        "ix:9,iy:8".into(),
        "ix:0,iy:5".into(),
        "ix:1073741824,iy:1".into(),
        "ix:1073741825,iy:4".into(),
        "ab:8".into(),
        "ec:1,ab:8".into(),
        "ec:1,ab:16,orig:1".into(),
        "ec:1,ab:13".into(),
        "ec:1,ab:8,aexp:5".into(),
        "ec:1,ab:16,aexp:5,apre:1".into(),
        "ec:1,ab:25".into(),
        "ec:2,ab:8,apre:1".into(),
        "or:0".into(),
        "or:5".into(),
        "or:8".into(),
        "or:9".into(),
        "c:0".into(),
        "c:1".into(),
        "c:2".into(),
        "c:4".into(),
        format!("it:{}", bits(100.0)),
        format!("it:{}", bits(10000.0)),
        format!("it:{nan}"),
        format!("it:{}", bits(-1.0)),
        format!("mn:{},rel:1,lb:{}", bits(0.5), bits(2.0)),
        "anim:1".into(),
        "anim:1,td:0".into(),
        "anim:1,tn:0".into(),
        "anim:1,tn:30,td:1001,nl:3,tc:1".into(),
        "orig:1,bits:16".into(),
        "orig:1,bits:12".into(),
        "ec:4".into(),
        "ec:5".into(),
        "ec:256".into(),
        "ec:257".into(),
        "prev:1,px:4,py:4".into(),
        "cont:1,pad:1793,pad:65347".into(),
    ];
    let mut requests = Vec::new();
    for info in &infos {
        let b = if info.is_empty() {
            RGB8.to_string()
        } else {
            format!("{RGB8},{info}")
        };
        for script in [
            format!("{b} l S"),
            format!("L5 {b} l S e"),
            format!("L10 {b} l S"),
            format!("{b} G0 S"),
            format!("{b} G1 S"),
            format!("{RGB8} G0 {b} l S"),
            format!("{b} Bw:3,h:3 S"),
        ] {
            requests.push(run(0, 0, &script));
        }
    }
    for level in [-2, -1, 0, 4, 5, 6, 10, 11] {
        requests.push(run(0, 0, &format!("L{level} l {RGB8} l S")));
    }
    compare("basic-info", requests);
}

#[test]
fn public_encoder_extra_channel_setters_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let one = bits(1.0);
    let half = bits(0.5);
    let mut requests = Vec::new();
    let base = "Bw:8,h:8,ec:3";
    for index in 0..4 {
        for (channel_type, bits_per_sample, exponent) in [
            (0, 8, 0),
            (1, 16, 0),
            (2, 12, 0),
            (3, 13, 0),
            (4, 8, 0),
            (5, 8, 0),
            (6, 24, 0),
            (16, 8, 0),
            (17, 8, 0),
            (0, 0, 0),
            (0, 25, 0),
            (0, 16, 5),
            (0, 32, 8),
            (0, 12, 9),
        ] {
            let k = format!(
                "K{index},{channel_type},{bits_per_sample},{exponent},{},{},{},{one},{half},0,{one}",
                index % 3,
                index % 2,
                index
            );
            requests.push(run(0, 0, &format!("{base} {k} l S")));
            requests.push(run(0, 0, &format!("L5 {base} {k} l S")));
        }
        for name in ["-", "6e616d65", "00", "616200", &"7a".repeat(300)] {
            requests.push(run(0, 0, &format!("{base} n{index},{name} S")));
        }
    }
    for script in [
        format!("K0,0,8,0,0,0,0,{one},{one},{one},{one} n0,61 S"),
        format!("Bw:8,h:8,ec:1,ab:8 K0,2,10,0,1,1,0,{one},{half},{one},{half} S"),
        "Bw:8,h:8,ec:2 n1,6162 Bw:8,h:8,ec:1 S Bw:8,h:8,ec:3 S".into(),
        "Bw:8,h:8,ec:1,ab:8,orig:1 K0,0,16,0,0,0,0,0,0,0,0 l S".into(),
    ] {
        requests.push(run(0, 0, &script));
    }
    compare("extra-channels", requests);
}

fn icc_profiles() -> (String, String) {
    let profiles = super::original_observations(&["epub-icc 0".into(), "epub-icc 1".into()]);
    (profiles[0].clone(), profiles[1].clone())
}

#[test]
fn public_encoder_color_setters_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let (rgb, gray) = icc_profiles();
    let gamma = 0.45f64.to_bits();
    let encodings = [
        "0.1.1.13.0.0".to_string(),
        "0.1.1.13.0.3".into(),
        "0.1.1.16.0.1".into(),
        "0.1.1.18.0.2".into(),
        "0.1.1.8.0.0".into(),
        "0.11.11.17.0.0".into(),
        "0.10.9.1.0.0".into(),
        "1.1.1.13.0.0".into(),
        "1.2.1.8.0.0".into(),
        "0.2.2.8.0.0".into(),
        format!("0.1.1.65535.{gamma}.0"),
        "0.1.1.65535.0.0".into(),
        "2.1.1.13.0.0".into(),
        "3.1.1.13.0.0".into(),
        "0.15.1.13.0.0".into(),
        "0.1.15.13.0.0".into(),
        "0.1.1.99.0.0".into(),
        "x:0:2:4600877379321698714:4600877379321698714:2:4604930618986332160:\
         4599075939470750515:4598895795485661266:4604480259023595110:\
         4594572339843380019:4589168020290535424:13:0:1"
            .into(),
    ];
    let mut ops: Vec<String> = ["G0", "G1", "g0", "g1"].map(String::from).to_vec();
    ops.extend(encodings.iter().map(|e| format!("C{e}")));
    ops.extend([
        format!("Q{rgb}"),
        format!("Q{gray}"),
        "Q00010203".into(),
        "Q-".into(),
        format!("Q{}", &rgb[..200]),
    ]);
    let bases = [
        "".to_string(),
        RGB8.into(),
        format!("{RGB8},c:1"),
        format!("{RGB8},orig:1"),
        format!("{RGB8},c:1,orig:1"),
        format!("{RGB8},it:{}", bits(400.0)),
    ];
    let mut requests = Vec::new();
    for base in &bases {
        for op in &ops {
            requests.push(run(0, 0, &format!("{base} {op} l S")));
            requests.push(run(0, 0, &format!("{base} {op} G0 S")));
        }
        requests.push(run(0, 0, &format!("{base} M Q{rgb} S")));
        requests.push(run(0, 0, &format!("{base} C0.1.1.16.0.1 {RGB8} S")));
    }
    compare("color", requests);
}

#[test]
fn public_encoder_frame_setting_options_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let mut ids: Vec<u32> = (0..=43).collect();
    ids.extend([100, 65534, 65535]);
    let values: [i64; 24] = [
        -3,
        -2,
        -1,
        0,
        1,
        2,
        3,
        4,
        5,
        7,
        8,
        9,
        10,
        11,
        12,
        15,
        16,
        41,
        42,
        70913,
        70914,
        i64::MIN,
        i64::MAX,
        4294967296,
    ];
    let floats = [
        -2.0f32,
        -1.0,
        -0.75,
        -0.5,
        -0.25,
        0.0,
        -0.0,
        0.5,
        33.3,
        100.0,
        100.5,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        1e-40,
    ];
    let mut requests = Vec::new();
    for id in &ids {
        let mut script = String::from("s-");
        for value in values {
            script.push_str(&format!(" o0,{id},{value}"));
        }
        requests.push(run(0, 0, &format!("{script} S")));
        for value in values {
            requests.push(run(0, 0, &format!("s- o0,{id},{value} S")));
        }
        for value in floats {
            requests.push(run(0, 0, &format!("s- f0,{id},{} S", bits(value))));
        }
    }
    for value in [0, 1, 10, 11, 12] {
        requests.push(run(0, 0, &format!("A s- o0,0,{value} S")));
        requests.push(run(0, 0, &format!("s- A o0,0,{value} S")));
    }
    for script in [
        format!("{RGB8} s- o0,39,1 S"),
        format!("{RGB8},orig:1 s- o0,39,1 S"),
        format!("s- o0,39,1 {RGB8} S"),
        "s- s- o1,32,7 S x S".into(),
        "s- o0,0,3 o0,12,1 s0 o1,0,9 S".into(),
    ] {
        requests.push(run(0, 0, &script));
    }
    compare("options", requests);
}

#[test]
fn public_encoder_distances_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let distances = [
        -1.0f32,
        -0.0,
        0.0,
        0.001,
        0.0099,
        0.0499,
        0.05,
        0.06,
        1.0,
        2.9,
        25.0,
        25.0001,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
    ];
    let bases = [
        String::new(),
        RGB8.to_string(),
        format!("{RGB8},orig:1"),
        format!("{RGB8},ec:2"),
    ];
    let mut requests = Vec::new();
    for base in &bases {
        for distance in distances {
            requests.push(run(0, 0, &format!("{base} s- d0,{} S", bits(distance))));
        }
        requests.push(run(0, 0, &format!("{base} s- y0,1 S y0,0 S")));
    }
    for index in 0..3 {
        for distance in distances {
            let d = bits(distance);
            requests.push(run(0, 0, &format!("{RGB8},ec:2 s- D0,{index},{d} S")));
            requests.push(run(0, 0, &format!("s- {RGB8},ec:2 D0,{index},{d} S")));
        }
    }
    // JxlEncoderDistanceFromQuality over its branches, boundaries and
    // exceptional values; 50 calls per history.
    let mut qualities: Vec<f32> = (-200..=220).map(|q| q as f32 * 0.5).collect();
    qualities.extend([
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        -0.0,
        29.999998,
        30.000002,
        99.99999,
        100.00001,
        f32::MIN_POSITIVE,
        f32::MAX,
        f32::MIN,
    ]);
    let mut seed = 0x51u64;
    for _ in 0..400 {
        qualities.push(f32::from_bits(super::next(&mut seed) as u32 % 0x42dc_0000));
    }
    for chunk in qualities.chunks(50) {
        let ops: Vec<String> = chunk.iter().map(|q| format!("q{}", bits(*q))).collect();
        requests.push(run(0, 0, &ops.join(" ")));
    }
    compare("distance", requests);
}

#[test]
fn public_encoder_frame_headers_and_names_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let headers = [
        "0,0,0,1,0,0,0,0,0,0,0,0,0,0",
        "5,7,3,0,0,0,0,0,0,2,1,0,1,1",
        "0,0,0,1,1,-5,3,4,2,1,3,1,0,2",
        "0,0,0,1,0,0,0,0,0,0,4,0,0,0",
        "0,0,0,1,0,0,0,0,0,0,0,1,0,0",
        "0,0,0,1,0,0,0,0,0,0,0,2,0,0",
        "0,0,0,1,0,0,0,0,0,0,0,3,0,0",
        "0,0,0,1,0,0,0,0,0,4,3,0,0,3",
        "1,2,3,4,1,2147483647,-2147483648,4294967295,1,7,0,0,7,4294967295",
    ];
    let mut requests = Vec::new();
    for header in headers {
        for base in [RGB8.to_string(), format!("{RGB8},ec:2"), String::new()] {
            requests.push(run(0, 0, &format!("{base} s- h0,{header} S")));
        }
    }
    let long = "61".repeat(1071);
    let longer = "62".repeat(1072);
    for name in ["~", "-", "6672616d65", "61006263", &long, &longer] {
        requests.push(run(0, 0, &format!("s- N0,{name} S")));
        requests.push(run(0, 0, &format!("s- N0,{name} h0,{} S", headers[1])));
        requests.push(run(0, 0, &format!("s- h0,{} N0,{name} S", headers[1])));
    }
    for index in 0..3 {
        for blend in ["0,0,0,0", "2,1,1,1", "4,3,2,0", "7,7,5,3"] {
            requests.push(run(0, 0, &format!("{RGB8},ec:2 s- t0,{index},{blend} S")));
        }
    }
    requests.push(run(0, 0, "s- t0,0,1,0,0,0 S"));
    requests.push(run(
        0,
        0,
        &format!("s- {RGB8},ec:3 t0,2,1,0,0,0 {RGB8},ec:1 t0,0,2,0,0,0 S"),
    ));
    for depth in ["0,0,0", "1,8,0", "2,8,0", "2,16,5", "3,1,1", "3,0,0"] {
        requests.push(run(0, 0, &format!("s- W0,{depth} S")));
    }
    requests.push(run(
        0,
        0,
        &format!(
            "{RGB8},ec:1 s- o0,0,3 d0,{} N0,616263 h0,{} t0,0,1,0,0,0 W0,1,0,0 s0 S x S",
            bits(2.0),
            headers[2]
        ),
    ));
    compare("frame-settings", requests);
}

/// The minimum buffer size of SetFromBuffer for one channel.
fn buffer_size(xsize: usize, ysize: usize, channels: usize, data_type: u32, align: usize) -> usize {
    let bits = match data_type {
        2 => 8,
        3 | 5 => 16,
        0 => 32,
        _ => 0,
    };
    let row = xsize * channels * bits / 8;
    let stride = if align < 2 || row.is_multiple_of(align) {
        row
    } else {
        row + align - row % align
    };
    stride * (ysize - 1) + row
}

#[test]
fn public_encoder_frame_input_and_rejection_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let images = [
        ("Bw:8,h:8", 8, 8, 3, 0),
        ("Bw:7,h:5", 7, 5, 3, 0),
        ("Bw:7,h:5,c:1", 7, 5, 1, 0),
        ("Bw:7,h:5,ec:1,ab:8", 7, 5, 3, 1),
        ("Bw:7,h:5,c:1,ec:1,ab:16,bits:16,orig:1", 7, 5, 1, 1),
        ("Bw:9,h:3,ec:2", 9, 3, 3, 2),
    ];
    let formats = [
        (1, 2),
        (2, 2),
        (3, 2),
        (4, 2),
        (3, 3),
        (3, 0),
        (3, 5),
        (4, 5),
        (3, 1),
        (3, 4),
        (3, 6),
    ];
    let mut requests = Vec::new();
    for (index, &(image, xsize, ysize, color, ec)) in images.iter().enumerate() {
        for (f, &(channels, data_type)) in formats.iter().enumerate() {
            let endianness = (index + f) % 3;
            let align = [0, 1, 3, 4, 16][(index * 3 + f) % 5];
            let min = buffer_size(xsize, ysize, channels, data_type, align);
            let color_op = match (index + f) % 3 {
                0 => String::new(),
                1 => format!(" G{}", u8::from(color == 1)),
                _ => format!(" g{}", u8::from(color == 1)),
            };
            for size in [min.saturating_sub(1), min, min + 5] {
                let fmt = format!("{channels},{data_type},{endianness},{align}");
                requests.push(run(
                    0,
                    0,
                    &format!("{image}{color_op} s- a0,{fmt},{size} S p0 S p64"),
                ));
            }
            if ec > 0 {
                let ec_min = buffer_size(xsize, ysize, 1, data_type, align);
                let fmt = format!("{channels},{data_type},{endianness},{align}");
                let ec_fmt = format!("1,{data_type},{endianness},{align}");
                requests.push(run(
                    0,
                    0,
                    &format!(
                        "{image} G{} s- a0,{fmt},{min} E0,{ec_fmt},{ec_min},0 \
                         E0,{ec_fmt},{},{} E0,{ec_fmt},{ec_min},{ec} S p0 p64",
                        u8::from(color == 1),
                        ec_min.saturating_sub(1),
                        ec - 1
                    ),
                ));
            }
        }
    }
    let frame = "a0,3,2,0,0,192";
    for script in [
        // Order and configuration rejections.
        format!("s- {frame} S"),
        format!("{RGB8} s- F {frame} S"),
        format!("{RGB8} s- Z {frame} S"),
        format!("s- y0,1 {RGB8} {frame} S"),
        format!("s- o0,39,1 {RGB8} {frame} S"),
        format!("{RGB8},c:1 s- {frame} S"),
        format!("{RGB8} s- a0,1,2,0,0,64 S"),
        format!("{RGB8} s- a0,4,2,0,0,256 S"),
        format!("{RGB8} s- o0,41,1 a0,4,2,0,0,256 S p64"),
        format!("{RGB8} s- o0,41,2 a0,4,2,0,0,256 S"),
        // Crops, resampling and already-downsampled dimensions.
        format!("{RGB8} s- h0,0,0,0,1,1,2,3,4,3,0,0,0,0,0 a0,3,2,0,0,36 S p64"),
        format!("{RGB8} s- h0,0,0,0,1,1,0,0,0,3,0,0,0,0,0 a0,3,2,0,0,36 S"),
        format!("{RGB8} s- o0,4,1 {frame} S"),
        format!("{RGB8} s- o0,2,2 o0,4,1 a0,3,2,0,0,48 S p64"),
        format!("{RGB8} s- o0,2,8 o0,4,1 a0,3,2,0,0,3 S"),
        format!("{RGB8} s- u2,0 u4,1 u8,1 u8,-1 u3,0 u2,-2 u2,2 S"),
        // Null buffers and pixel formats without bytes per pixel.
        format!("{RGB8} s- a0,3,2,0,0,~ S"),
        format!("{RGB8} s- a0,3,1,0,0,~ S p0 p1"),
        format!("{RGB8} s- a0,3,4,0,0,0 S"),
        // Extra-channel buffers in the wrong order or state.
        "Bw:7,h:5,ec:1 s- E0,1,2,0,0,35,0 S".into(),
        "Bw:7,h:5,ec:1 G0 s- E0,1,2,0,0,35,0 S".into(),
        "Bw:7,h:5,ec:1 G0 s- a0,3,2,0,0,105 F E0,1,2,0,0,35,0 S".into(),
        "Bw:7,h:5,ec:1 G0 s- a0,3,2,0,0,105 E0,1,2,0,0,~,0 E0,1,1,0,0,~,0 S".into(),
        "Bw:7,h:5,ec:1 s- a0,3,2,0,0,105 E0,1,2,0,0,35,0 S".into(),
        // Several queued frames and settings.
        format!("{RGB8} s- s- o1,0,9 {frame} a1,3,2,0,0,192 a0,3,3,0,0,384 S p0 S"),
        format!("{RGB8} s- {frame} x {RGB8} s- {frame} S"),
        // Fast lossless at effort 1 and its near misses.
        format!("{RGB8},orig:1 s- o0,0,1 y0,1 {frame} S"),
        format!("{RGB8},orig:1,c:1 s- o0,0,1 y0,1 a0,1,2,0,0,64 S"),
        format!("{RGB8},orig:1,bits:16 s- o0,0,1 y0,1 a0,3,3,0,0,384 S"),
        format!("{RGB8},orig:1,ec:1,ab:8 s- o0,0,1 y0,1 a0,4,2,0,0,256 S"),
        format!("{RGB8},orig:1,ec:1,ab:8 s- o0,0,1 y0,1 o0,41,1 a0,4,2,0,0,256 S p8"),
        format!("{RGB8},orig:1 s- o0,0,2 y0,1 {frame} S p8"),
        format!("{RGB8},orig:1 s- o0,0,1 y0,1 N0,61 {frame} S p8"),
        format!("{RGB8},orig:1 s- o0,0,1 y0,1 o0,31,1 {frame} S p8"),
        format!("{RGB8},orig:1,bits:10 s- o0,0,1 y0,1 a0,3,3,0,0,384 S p8"),
        format!("{RGB8},orig:1,bits:10 s- o0,0,1 y0,1 W0,1,0,0 a0,3,3,0,0,384 S p8"),
        format!("{RGB8},orig:1 s- o0,0,1 y0,1 a0,3,0,0,0,768 S p8"),
        format!("{RGB8},orig:1,anim:1 s- o0,0,1 y0,1 {frame} S p8"),
        format!("{RGB8},orig:1 s- o0,0,1 d0,0 {frame} S"),
    ] {
        requests.push(run(0, 0, &script));
        requests.push(run(1, 0, &script));
    }
    compare("frames", requests);
}

#[test]
fn public_encoder_boxes_and_output_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let types = [
        "45786966", "786d6c20", "6a756d62", "6a786c63", "6a786c70", "6a627264", "62726f62",
        "6a786c69", "00000000",
    ];
    let mut requests = Vec::new();
    for box_type in types {
        for compress in 0..2 {
            requests.push(run(0, 0, &format!("X O{box_type},12,{compress} S p0 S p1")));
            requests.push(run(1, 0, &format!("O{box_type},3,{compress} S")));
        }
    }
    for script in [
        "X Y O45786966,4,0 S",
        "X Z O45786966,4,0 S",
        "X O45786966,0,0 O45786966,4096,1 S x O45786966,4,0 S",
        "U1 J1 X L10 U0 J0 L5 S",
        "p0 p1 p64 S",
        "Bw:8,h:8 p8 Z p8 x p0 S",
        "X O45786966,4,0 p0 S Z p0 p1",
        "Bw:8,h:8 G0 s- a0,3,2,0,0,192 Z p0 p0 S p7",
    ] {
        requests.push(run(0, 0, script));
        requests.push(run(1, 0, script));
    }
    compare("boxes-output", requests);
}

#[test]
fn public_encoder_output_wrapper_buffer_mode_matches_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let mut requests = vec![
        "epub-wrap P F P".to_string(),
        "epub-wrap A0 G1,4,3,1 F P".into(),
        "epub-wrap G0,4,3,1 G1,0,0,1 R1,8,5,2 F P".into(),
        "epub-wrap A10 G1,4,3,1 F P D20,2 F A30 P".into(),
        "epub-wrap D9,1 k4 D3,2 F A8 F P K2 K12 F".into(),
        "epub-wrap A64 H8,20,3 F H16,0,4 F P".into(),
    ];
    let mut seed = 0xE11Cu64;
    let mut next = |bound: u64| super::next(&mut seed) % bound;
    for _ in 0..600 {
        let count = 6 + next(13) as usize;
        let avail_at = match next(10) {
            0..=3 => Some(0),
            4..=6 => Some(next(count as u64) as usize),
            _ => None,
        };
        let mut ops = Vec::new();
        for i in 0..count {
            if avail_at == Some(i) {
                ops.push(format!("A{}", next(81)));
            }
            ops.push(match next(9) {
                0 | 1 => format!("G{},{},{},{}", next(7), next(25), next(31), next(9)),
                2 => format!("R{},{},{},{}", 1 + next(6), next(25), next(31), next(9)),
                3 | 4 => format!("D{},{}", next(31), next(9)),
                5 => format!("k{}", next(11)),
                6 => format!("H{},{},{}", 1 + next(12), next(21), next(9)),
                7 => "F".into(),
                _ => "P".into(),
            });
        }
        ops.push("F".into());
        ops.push("P".into());
        requests.push(format!("epub-wrap {}", ops.join(" ")));
    }
    super::compare(requests);
}

/// A ProcessOutput schedule: 0, 1, 7 and 64 bytes, then doubling, until the
/// sum exceeds `total`.
pub(super) fn output_schedule(total: usize) -> String {
    let mut ops = vec!["p0".to_string(), "p1".into(), "p7".into()];
    let mut sum = 8;
    let mut avail = 64;
    while sum <= total {
        ops.push(format!("p{avail}"));
        sum += avail;
        avail *= 2;
    }
    ops.join(" ")
}

/// Data types of the lossy gate: (JxlDataType, bytes per sample, basic-info
/// bit depth fields).
const LOSSY_TYPES: [(u32, usize, &str); 4] = [
    (2, 1, ""),
    (3, 2, ",bits:16"),
    (5, 2, ",bits:16,exp:5"),
    (0, 4, ",bits:32,exp:8"),
];

/// Distances of the admitted profile (below kMinButteraugliForDots): below
/// 0.7 the original skips the AR heuristics (epf_iters == 0 at kSquirrel);
/// from 0.7 it runs them with the decoder in the loop.
const LOSSY_DISTANCES: [f32; 11] = [0.5, 1.0, 0.1, 1.5, 2.9, 0.69, 0.7, 2.0, 0.05, 0.3, 0.001];

/// One lossy history: basic info, optional color encoding and settings, one
/// frame of generated content, CloseInput and a ProcessOutput schedule.
#[expect(clippy::too_many_arguments, reason = "One history's fields")]
fn lossy_history(
    xsize: usize,
    ysize: usize,
    gray: bool,
    type_index: usize,
    content: usize,
    distance: f32,
    variant: usize,
    extra_info: &str,
    extra_settings: &str,
) -> String {
    let (data_type, bytes, depth) = LOSSY_TYPES[type_index];
    let channels = if gray { 1 } else { 3 };
    let endianness = variant % 3;
    let align = [0, 1, 4, 16, 3][variant % 5];
    let row = xsize * channels * bytes;
    let stride = if align < 2 || row.is_multiple_of(align) {
        row
    } else {
        row + align - row % align
    };
    let size = stride * (ysize - 1) + row + usize::from(variant % 4 == 3) * 5;
    let mut info = format!("Bw:{xsize},h:{ysize}{depth}{extra_info}");
    if gray {
        info.push_str(",c:1");
    }
    if variant % 7 == 2 {
        info.push_str(&format!(",it:{}", bits(100.0)));
    }
    let color = match variant % 3 {
        0 => String::new(),
        1 => format!(" G{}", u8::from(gray)),
        _ => format!(" g{}", u8::from(gray)),
    };
    let encoded_bound = xsize * ysize * channels * 4 + 2048;
    format!(
        "{info}{color} s- d0,{}{extra_settings} \
         a0,{channels},{data_type},{endianness},{align},{size},{content},{xsize},{ysize} Z {}",
        bits(distance),
        output_schedule(encoded_bound)
    )
}

/// Every history of an admitted lossy family must match without admission,
/// and the original must encode it: the last ProcessOutput succeeds with a
/// codestream.
pub(super) fn compare_admitted(family: &str, requests: Vec<String>) {
    let count = requests.len();
    let originals = original_runs_and_probes(&requests);
    for (request, cpp) in requests.iter().zip(&originals.runs) {
        let last = cpp.rsplit(" p:").next().unwrap_or("");
        assert!(
            cpp.contains(" p:") && last.starts_with("0,") && !output_bytes(cpp).is_empty(),
            "the original encodes the history: {request}"
        );
    }
    let exact = compare_counted_with(family, requests, Some(originals));
    assert_eq!(exact, count, "{family}: every admitted history is exact");
}

#[test]
fn public_encoder_lossy_vardct_small_sizes_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let mut sizes = vec![(1, 1), (7, 7), (8, 8), (9, 17)];
    sizes.extend((41..=48).map(|x| (x, 15)));
    let mut requests = Vec::new();
    let mut variant = 0;
    for &(xsize, ysize) in &sizes {
        for gray in [false, true] {
            for type_index in 0..4 {
                for content in 1..=4 {
                    let distance = LOSSY_DISTANCES[variant % LOSSY_DISTANCES.len()];
                    requests.push(run(
                        0,
                        0,
                        &lossy_history(
                            xsize, ysize, gray, type_index, content, distance, variant, "", "",
                        ),
                    ));
                    variant += 1;
                }
            }
        }
    }
    compare_admitted("lossy-small", requests);
}

#[test]
fn public_encoder_lossy_vardct_large_sizes_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let sizes = [(63, 129), (256, 256), (257, 255), (512, 1024)];
    let mut requests = Vec::new();
    let mut variant = 0;
    for &(xsize, ysize) in &sizes {
        for gray in [false, true] {
            for content in 1..=4 {
                let distance = [1.0, 2.9, 0.5, 1.5][variant % 4];
                requests.push(run(
                    0,
                    0,
                    &lossy_history(
                        xsize,
                        ysize,
                        gray,
                        variant % 4,
                        content,
                        distance,
                        variant,
                        "",
                        "",
                    ),
                ));
                variant += 1;
            }
        }
    }
    compare_admitted("lossy-large", requests);
}

#[test]
fn public_encoder_lossy_vardct_d05_and_settings_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let sizes = [
        (1, 1),
        (7, 7),
        (8, 8),
        (9, 17),
        (45, 15),
        (63, 129),
        (256, 256),
        (257, 255),
        (512, 1024),
    ];
    let mut requests = Vec::new();
    for (index, &(xsize, ysize)) in sizes.iter().enumerate() {
        // d1.0 and d0.5 at both intensity targets (variant % 7 == 2 sets 100
        // nits).
        for distance in [1.0, 0.5] {
            for base in [0, 2] {
                let variant = base + index * 7;
                requests.push(run(
                    0,
                    0,
                    &lossy_history(xsize, ysize, false, 0, 4, distance, variant, "", ""),
                ));
                requests.push(run(
                    0,
                    0,
                    &lossy_history(xsize, ysize, true, 3, 4, distance, variant, "", ""),
                ));
            }
        }
    }
    // Buffering values that keep the one-shot path, explicit effort 7 and
    // 16 groups with buffering 0.
    for buffering in [-1, 0, 1, 2, 3] {
        requests.push(run(
            0,
            0,
            &lossy_history(
                512,
                1024,
                false,
                0,
                4,
                0.3,
                5,
                "",
                &format!(" o0,34,{buffering}"),
            ),
        ));
    }
    requests.push(run(
        0,
        0,
        &lossy_history(64, 64, false, 1, 2, 0.5, 6, "", " o0,0,7"),
    ));
    requests.push(run(
        0,
        0,
        &lossy_history(1024, 1024, false, 0, 4, 0.5, 0, "", " o0,34,0"),
    ));
    // Bit depth from the codestream and a custom bit depth for uint16 input.
    for (info_bits, depth) in [(",bits:12", "1,0,0"), (",bits:16", "2,10,0")] {
        requests.push(run(
            0,
            0,
            &lossy_history(
                19,
                23,
                false,
                1,
                4,
                0.5,
                4,
                info_bits,
                &format!(" W0,{depth}"),
            ),
        ));
    }
    // Basic-info metadata: orientation.
    for orientation in [1, 5, 8] {
        requests.push(run(
            0,
            0,
            &lossy_history(
                21,
                13,
                false,
                0,
                2,
                0.5,
                0,
                &format!(",or:{orientation}"),
                "",
            ),
        ));
    }
    compare_admitted("lossy-settings", requests);
}

#[test]
fn public_encoder_lossy_vardct_admissions_and_rejections_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let mut requests = Vec::new();
    // Distances from 0.7 run the AR heuristics (exact since the AR
    // translation), at the gate's d1.0, d1.5 and d2.9 and at 0.7.
    for (index, distance) in [0.7f32, 1.0, 1.5, 2.9].into_iter().enumerate() {
        for (xsize, ysize) in [(1, 1), (9, 17), (256, 256)] {
            requests.push(run(
                0,
                0,
                &lossy_history(
                    xsize,
                    ysize,
                    index % 2 == 1,
                    index,
                    4,
                    distance,
                    index,
                    "",
                    "",
                ),
            ));
        }
    }
    // An explicit EPF setting is outside the profile (FrameProfile).
    requests.push(run(
        0,
        0,
        &lossy_history(16, 16, false, 0, 4, 0.5, 0, "", " o0,9,1"),
    ));
    // More than 8 groups take the streaming path (exact since step 2).
    for (xsize, ysize, buffering) in [(768, 768, -1), (2049, 300, 2), (768, 769, 3)] {
        requests.push(run(
            0,
            0,
            &lossy_history(
                xsize,
                ysize,
                false,
                0,
                2,
                0.5,
                0,
                "",
                &format!(" o0,34,{buffering}"),
            ),
        ));
    }
    // Outside the one-shot profile (FrameProfile): another effort, modular,
    // lossless, a non-default option, an unclosed (non-last) frame, a crop,
    // a custom memory manager, d >= 3.
    for settings in [
        " o0,0,6",
        " o0,0,9",
        " o0,11,1",
        " y0,1",
        " o0,10,0",
        " o0,6,0",
        " o0,1,1",
        " o0,13,1",
        " h0,0,0,0,1,1,0,0,8,8,0,0,0,0,0",
    ] {
        requests.push(run(
            0,
            0,
            &lossy_history(16, 16, false, 0, 4, 0.5, 0, "", settings),
        ));
    }
    // Custom memory manager (admitted in step 13, checked with exact sizes and
    // allocation/free interleaving via mm = 3).
    requests.push(run(
        3,
        0,
        &lossy_history(16, 16, false, 0, 4, 0.5, 0, "", ""),
    ));
    requests.push(run(
        0,
        0,
        &lossy_history(16, 16, false, 0, 4, 3.0, 0, "", ""),
    ));
    requests.push(run(
        0,
        0,
        &lossy_history(16, 16, false, 0, 4, 0.5, 0, "", "").replacen(" Z ", " ", 1),
    ));
    // Rejections of the step 1 gate before any output: a frame before basic
    // info, after CloseInput, with a short buffer, invalid distances, and a
    // gray color encoding for an RGB image.
    let frame = "a0,3,2,0,0,192,4,8,8";
    for script in [
        format!("s- {frame} p64"),
        format!("Bw:8,h:8 s- Z {frame} p64"),
        "Bw:8,h:8 s- a0,3,2,0,0,191,4,8,8 Z p64".to_string(),
        format!("Bw:8,h:8 s- d0,{} {frame} Z p64", bits(-1.0)),
        format!("Bw:8,h:8 s- d0,{} {frame} Z p64", bits(25.5)),
        format!("Bw:8,h:8 G1 s- {frame} Z p64"),
        format!("Bw:8,h:8 s- o0,0,10 {frame} Z p64"),
    ] {
        requests.push(run(0, 0, &script));
    }
    compare("lossy-admissions", requests);
}

/// The codestream bytes that one Rust history wrote through ProcessOutput.
pub(super) fn encoded_bytes(request: &str) -> Vec<u8> {
    let mut args = request.split_whitespace();
    assert_eq!(args.next(), Some("epub-run"));
    let observation = driver::observe(&mut args);
    let mut bytes = Vec::new();
    for field in observation.text.split(' ') {
        let Some(result) = field.strip_prefix("p:") else {
            continue;
        };
        let parts: Vec<&str> = result.split(',').collect();
        let written: usize = parts[1].parse().unwrap();
        let hex = parts[3].split('/').next().unwrap();
        for i in 0..written {
            bytes.push(u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap());
        }
    }
    bytes
}

/// Decode-back: the Rust encoder's codestreams, which equal the original's
/// byte for byte (see the families above), decoded by the Rust public decoder
/// and by the original decoder give identical events, metadata and pixels
/// (float and uint8 output, whole-file and small input chunks).
#[test]
fn public_encoder_lossy_vardct_decode_back_matches_original_decoder() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let mut sizes = vec![
        (1, 1),
        (7, 7),
        (8, 8),
        (9, 17),
        (43, 15),
        (63, 129),
        (257, 255),
    ];
    sizes.push((512, 1024));
    let mut requests = Vec::new();
    for (index, &(xsize, ysize)) in sizes.iter().enumerate() {
        for gray in [false, true] {
            let variant = index * 3 + usize::from(gray);
            let distance = LOSSY_DISTANCES[variant % LOSSY_DISTANCES.len()];
            let history = run(
                0,
                0,
                &lossy_history(
                    xsize,
                    ysize,
                    gray,
                    variant % 4,
                    1 + variant % 4,
                    distance,
                    variant,
                    "",
                    "",
                ),
            );
            let file = driver::hex(&encoded_bytes(&history));
            requests.push(format!(
                "dpub-run 0 0 {file} s5184 F3.0.0.0.0 L1,1000000,0,1000,1"
            ));
            requests.push(format!(
                "dpub-run 0 0 {file} s5120 F4.2.0.0.0 L2,64,0,1000,1"
            ));
        }
    }
    super::decoder_public::compare("lossy-decode-back", requests);
}

/// Encoder step 2: more than 8 groups take EncodeFrameStreaming, in output
/// mode 0 (collected sections, buffering -1 to 2) and 1 (buffering 3, TOC
/// written after the groups through output seeks).
#[test]
fn public_encoder_lossy_vardct_streaming_matches_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let cases = [
        (768, 768, -1),
        (768, 769, 0),
        (1000, 700, -1),
        (2049, 300, 1),
        (2049, 300, 2),
        (768, 768, 3),
        (1031, 517, 3),
        (1024, 1024, -1),
    ];
    let mut requests = Vec::new();
    for (index, &(xsize, ysize, buffering)) in cases.iter().enumerate() {
        for gray in [false, true] {
            let variant = index * 2 + usize::from(gray);
            let settings = if buffering == -1 {
                String::new()
            } else {
                format!(" o0,34,{buffering}")
            };
            requests.push(run(
                0,
                0,
                &lossy_history(
                    xsize,
                    ysize,
                    gray,
                    variant % 4,
                    1 + variant % 4,
                    [1.0, 0.5, 2.9, 1.5][variant % 4],
                    variant,
                    "",
                    &settings,
                ),
            ));
        }
    }
    compare_admitted("lossy-streaming", requests);
}

#[test]
fn public_encoder_lossy_vardct_smoke_matches_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let mut requests = Vec::new();
    for (w, h) in [(8usize, 8usize), (1, 1), (17, 9)] {
        for d in [0.5f32, 0.1, 1.0] {
            let size = w * h * 3;
            requests.push(run(
                0,
                0,
                &format!(
                    "Bw:{w},h:{h} s- d0,{} a0,3,2,0,0,{size} Z {}",
                    bits(d),
                    output_schedule(4 * size + 1024)
                ),
            ));
        }
    }
    compare("lossy-smoke", requests);
}

/// Alpha bit-depth fields of the basic info for each lossy data type. Alpha
/// deeper than 12 bits clears modular_16_bit_buffer_sufficient, so
/// VerifyLevelSettings requires level 10 and the original writes a container
/// (step 3); the raw-codestream profile keeps alpha at 12 bits or less.
const ALPHA_DEPTHS: [&str; 4] = [",ab:8", ",ab:12", ",ab:8", ",ab:10"];

/// One lossy history with an alpha channel: interleaved (gray-alpha or RGBA)
/// or, with `separate`, color plus a JxlEncoderSetExtraChannelBuffer alpha
/// plane. `alpha_mode` is the content generator's: 1 opaque, 2 a ramp with
/// transparent stripes, 3 a ramp without zeros.
#[expect(clippy::too_many_arguments, reason = "One history's fields")]
fn alpha_history(
    xsize: usize,
    ysize: usize,
    gray: bool,
    type_index: usize,
    content: usize,
    alpha_mode: usize,
    distance: f32,
    variant: usize,
    separate: bool,
    extra_info: &str,
    extra_settings: &str,
) -> String {
    let (data_type, bytes, depth) = LOSSY_TYPES[type_index];
    let color_channels = if gray { 1 } else { 3 };
    let channels = if separate {
        color_channels
    } else {
        color_channels + 1
    };
    let endianness = variant % 3;
    let align = [0, 1, 4, 16, 3][variant % 5];
    let stride = |channels: usize| {
        let row = xsize * channels * bytes;
        let stride = if align < 2 || row.is_multiple_of(align) {
            row
        } else {
            row + align - row % align
        };
        stride * (ysize - 1) + row
    };
    let size = stride(channels) + usize::from(variant % 4 == 3) * 5;
    let mut info = format!(
        "Bw:{xsize},h:{ysize}{depth},ec:1{}{extra_info}",
        ALPHA_DEPTHS[type_index]
    );
    if gray {
        info.push_str(",c:1");
    }
    if variant % 7 == 2 {
        info.push_str(&format!(",it:{}", bits(100.0)));
    }
    let color = match variant % 3 {
        0 => String::new(),
        1 => format!(" G{}", u8::from(gray)),
        _ => format!(" g{}", u8::from(gray)),
    };
    // JxlEncoderSetExtraChannelBuffer requires a set color encoding.
    let color = if separate && color.is_empty() {
        format!(" G{}", u8::from(gray))
    } else {
        color
    };
    let content = content + 16 * alpha_mode;
    let mut frame =
        format!("a0,{channels},{data_type},{endianness},{align},{size},{content},{xsize},{ysize}");
    if separate {
        frame.push_str(&format!(
            " E0,1,{data_type},{endianness},{align},{},0,{content},{xsize},{ysize}",
            stride(1)
        ));
    }
    let encoded_bound = xsize * ysize * (channels + 1) * 4 + 2048;
    format!(
        "{info}{color} s- d0,{}{extra_settings} {frame} Z {}",
        bits(distance),
        output_schedule(encoded_bound)
    )
}

/// Encoder step 4: lossy VarDCT with one lossless alpha channel at the
/// default settings, 8- and 16-bit integer input, interleaved RGBA and
/// gray-alpha rows, transparent and translucent alpha (SimplifyInvisible),
/// sizes from 1x1 to 512x1024 through the one-shot path.
#[test]
fn public_encoder_lossy_vardct_alpha_small_sizes_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let mut sizes = vec![(1, 1), (7, 7), (8, 8), (9, 17)];
    sizes.extend((41..=48).map(|x| (x, 15)));
    let mut requests = Vec::new();
    let mut variant = 0;
    for &(xsize, ysize) in &sizes {
        for gray in [false, true] {
            for type_index in 0..2 {
                for alpha_mode in [2, 3] {
                    let distance = LOSSY_DISTANCES[variant % LOSSY_DISTANCES.len()];
                    requests.push(run(
                        0,
                        0,
                        &alpha_history(
                            xsize,
                            ysize,
                            gray,
                            type_index,
                            1 + variant % 4,
                            alpha_mode,
                            distance,
                            variant,
                            false,
                            "",
                            "",
                        ),
                    ));
                    variant += 1;
                }
            }
        }
    }
    compare_admitted("alpha-small", requests);
}

#[test]
fn public_encoder_lossy_vardct_alpha_large_sizes_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let mut requests = Vec::new();
    let mut variant = 0;
    for &(xsize, ysize) in &[(63, 129), (256, 256), (257, 255), (512, 1024)] {
        for gray in [false, true] {
            for alpha_mode in [2, 3] {
                let distance = [1.0, 2.9, 0.5, 1.5, 0.7][variant % 5];
                requests.push(run(
                    0,
                    0,
                    &alpha_history(
                        xsize,
                        ysize,
                        gray,
                        variant % 2,
                        4,
                        alpha_mode,
                        distance,
                        variant,
                        false,
                        "",
                        "",
                    ),
                ));
                variant += 1;
            }
        }
    }
    compare_admitted("alpha-large", requests);
}

/// More than 8 groups with lossless alpha: ModularPartIsLossless holds, so
/// CanDoStreamingEncoding keeps the streaming path (the extra-channel check
/// excludes only lossy or responsive modular parts), and the alpha streams
/// are coded per DC group with local trees. Output modes 0 and 1, and
/// buffering 0 for the one-shot path at the same sizes.
#[test]
fn public_encoder_lossy_vardct_alpha_streaming_matches_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let cases = [
        (768, 768, -1),
        (768, 769, 0),
        (1000, 700, -1),
        (2049, 300, 1),
        (2049, 300, 2),
        (768, 768, 3),
        (1031, 517, 3),
        (1024, 1024, -1),
    ];
    let mut requests = Vec::new();
    for (index, &(xsize, ysize, buffering)) in cases.iter().enumerate() {
        for gray in [false, true] {
            let variant = index * 2 + usize::from(gray);
            let settings = if buffering == -1 {
                String::new()
            } else {
                format!(" o0,34,{buffering}")
            };
            requests.push(run(
                0,
                0,
                &alpha_history(
                    xsize,
                    ysize,
                    gray,
                    variant % 2,
                    1 + variant % 4,
                    2 + variant % 2,
                    [1.0, 0.5, 2.9, 1.5][variant % 4],
                    variant,
                    false,
                    "",
                    &settings,
                ),
            ));
        }
    }
    compare_admitted("alpha-streaming", requests);
}

/// Alpha variants of the admitted profile: fully opaque alpha (stripped by
/// the opacity scan, every type), the strip-alpha option, a separate alpha
/// buffer (JxlEncoderSetExtraChannelBuffer), premultiplied alpha (no
/// SimplifyInvisible), float16 and float32 color input with integer alpha,
/// low alpha bit depths, and text-like content with patches off.
#[test]
fn public_encoder_lossy_vardct_alpha_variants_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let mut requests = Vec::new();
    let mut push = |history: String| requests.push(run(0, 0, &history));
    for (index, &(xsize, ysize)) in [(1, 1), (9, 17), (45, 15), (256, 256), (768, 768)]
        .iter()
        .enumerate()
    {
        for type_index in 0..4 {
            let variant = index * 4 + type_index;
            let gray = variant % 2 == 1;
            let d = [1.0, 0.5, 2.9, 1.5][variant % 4];
            // Opaque: stripped at the default (auto) and if-opaque settings.
            for settings in ["", " o0,41,2"] {
                push(alpha_history(
                    xsize, ysize, gray, type_index, 4, 1, d, variant, false, "", settings,
                ));
            }
            // Translucent alpha with every input type.
            push(alpha_history(
                xsize, ysize, gray, type_index, 2, 2, d, variant, false, "", "",
            ));
            // A separate alpha plane.
            push(alpha_history(
                xsize,
                ysize,
                gray,
                type_index,
                4,
                2 + variant % 2,
                d,
                variant,
                true,
                "",
                "",
            ));
            // Premultiplied alpha.
            push(alpha_history(
                xsize, ysize, gray, type_index, 4, 2, d, variant, false, ",apre:1", "",
            ));
        }
    }
    for (xsize, ysize) in [(7, 7), (63, 129), (257, 255)] {
        for (variant, ab) in [1usize, 4, 7, 12].into_iter().enumerate() {
            let gray = variant % 2 == 0;
            // Low bit depths: ab overrides the type's default alpha depth.
            push(alpha_history(
                xsize,
                ysize,
                gray,
                0,
                4,
                2 + variant % 2,
                1.0,
                variant,
                false,
                &format!(",ab:{ab}"),
                "",
            ));
        }
        // Strip alpha forced, and never stripped.
        for settings in [" o0,41,1", " o0,41,0"] {
            push(alpha_history(
                xsize, ysize, false, 0, 4, 1, 1.0, 1, false, "", settings,
            ));
        }
        // Text-like content with alpha, patches off.
        push(alpha_history(
            xsize, ysize, false, 0, 5, 3, 1.0, 2, false, "", " o0,8,0",
        ));
    }
    compare_admitted("alpha-variants", requests);
}

/// Alpha settings: keep_invisible on and off, and lossy alpha through
/// JxlEncoderSetExtraChannelDistance (a lossy modular part: Squeeze and
/// quantization in the modular encoder, and no streaming path).
#[test]
fn public_encoder_lossy_vardct_alpha_settings_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let mut requests = Vec::new();
    for (index, &(xsize, ysize)) in [(1, 1), (9, 17), (45, 15), (63, 129), (257, 255), (768, 768)]
        .iter()
        .enumerate()
    {
        for (k, settings) in [
            " o0,12,1".to_string(),
            " o0,12,0".to_string(),
            format!(" D0,0,{}", bits(1.0)),
            format!(" D0,0,{}", bits(0.5)),
            format!(" D0,0,{}", bits(3.0)),
        ]
        .iter()
        .enumerate()
        {
            let variant = index * 5 + k;
            requests.push(run(
                0,
                0,
                &alpha_history(
                    xsize,
                    ysize,
                    variant % 2 == 1,
                    variant % 2,
                    1 + variant % 4,
                    2 + variant % 2,
                    [1.0, 0.5, 2.9, 1.5][variant % 4],
                    variant,
                    false,
                    "",
                    settings,
                ),
            ));
        }
    }
    compare_admitted("alpha-settings", requests);
}

/// The codestream bytes of a history's ProcessOutput results (an observation
/// line of either implementation).
fn output_bytes(text: &str) -> Vec<u8> {
    let mut bytes = Vec::new();
    for field in text.split(' ') {
        let Some(result) = field.strip_prefix("p:") else {
            continue;
        };
        let parts: Vec<&str> = result.split(',').collect();
        let Ok(written) = parts[1].parse::<usize>() else {
            continue;
        };
        let hex = parts[3].split('/').next().unwrap();
        for i in 0..written.min(hex.len() / 2) {
            bytes.push(u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap());
        }
    }
    bytes
}

/// Diagnostics: for each history in the file that JXL_ENCODER_PUBLIC_REQUESTS
/// names, the first divergence between the Rust and original observations:
/// the call, and for output the codestream byte offset.
#[test]
#[ignore = "diagnostics for a request file"]
fn public_encoder_first_divergence() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let Some(path) = std::env::var_os("JXL_ENCODER_PUBLIC_REQUESTS") else {
        return;
    };
    let requests: Vec<String> = std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect();
    let originals = super::original_observations(&requests);
    for (request, cpp) in requests.iter().zip(&originals) {
        let mut args = request.split_whitespace();
        args.next();
        let rust = driver::observe(&mut args);
        let r: Vec<&str> = rust.text.split(' ').collect();
        let c: Vec<&str> = cpp.split(' ').collect();
        let call = r.iter().zip(&c).position(|(a, b)| a != b);
        let (rb, cb) = (output_bytes(&rust.text), output_bytes(cpp));
        let byte = rb.iter().zip(&cb).position(|(a, b)| a != b);
        println!(
            "{}: first differing call {:?} ({}) byte {:?} sizes {}/{}",
            &request[..request.len().min(160)],
            call,
            call.map_or("", |i| &r[i][..r[i].len().min(12)]),
            byte,
            rb.len(),
            cb.len()
        );
    }
}

/// The patches option at 0 (JXL_ENC_FRAME_SETTING_PATCHES, Override::kOff):
/// LossyFrameHeuristics skips FindBestPatchDictionary, so every image of the
/// lossy profile encodes, including text-like content (content 5) that
/// FindTextLikePatches turns into patches at the default.
#[test]
fn public_encoder_lossy_vardct_patches_off_matches_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    const PATCHES_OFF: &str = " o0,8,0";
    let mut requests = Vec::new();
    let mut variant = 0;
    let mut sizes = vec![(1, 1), (7, 7), (8, 8), (9, 17)];
    sizes.extend((41..=48).step_by(3).map(|x| (x, 15)));
    for &(xsize, ysize) in &sizes {
        for gray in [false, true] {
            for type_index in 0..4 {
                for content in [1 + variant % 4, 5] {
                    let distance = LOSSY_DISTANCES[variant % LOSSY_DISTANCES.len()];
                    requests.push(run(
                        0,
                        0,
                        &lossy_history(
                            xsize,
                            ysize,
                            gray,
                            type_index,
                            content,
                            distance,
                            variant,
                            "",
                            PATCHES_OFF,
                        ),
                    ));
                    variant += 1;
                }
            }
        }
    }
    for &(xsize, ysize) in &[(63, 129), (96, 64), (256, 256), (257, 255), (512, 1024)] {
        for gray in [false, true] {
            for content in [4, 5] {
                let distance = [1.0, 2.9, 0.5, 1.5, 0.7][variant % 5];
                requests.push(run(
                    0,
                    0,
                    &lossy_history(
                        xsize,
                        ysize,
                        gray,
                        variant % 4,
                        content,
                        distance,
                        variant,
                        "",
                        PATCHES_OFF,
                    ),
                ));
                variant += 1;
            }
        }
    }
    // More than 8 groups: the streaming path (patches are never searched
    // there), output modes 0 and 1.
    for (xsize, ysize, buffering) in [(768, 768, -1), (1031, 517, 3), (2049, 300, 2)] {
        let settings = if buffering == -1 {
            PATCHES_OFF.to_string()
        } else {
            format!("{PATCHES_OFF} o0,34,{buffering}")
        };
        requests.push(run(
            0,
            0,
            &lossy_history(xsize, ysize, false, 0, 5, 1.0, variant, "", &settings),
        ));
        variant += 1;
    }
    compare_admitted("lossy-patches-off", requests);
}

/// Text-like content at the default patches setting: FindTextLikePatches
/// (compared with the original by `ecf-patches`) finds patches, and the
/// encode returns the PatchDictionary admission result after an exact prefix.
/// Lossy VarDCT on text-like content with default patches (encoder step 5,
/// issue #114): every history finds patches (its codestream differs from the
/// patches-off codestream) and matches the original byte-for-byte, including
/// the Modular patch reference frame.
#[test]
fn public_encoder_lossy_vardct_text_like_default_admission_matches_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let mut requests = Vec::new();
    for (index, &(xsize, ysize)) in [(64, 64), (96, 64), (63, 129), (256, 256)]
        .iter()
        .enumerate()
    {
        for distance in [0.5f32, 1.0, 2.9] {
            requests.push(run(
                0,
                0,
                &lossy_history(xsize, ysize, index % 2 == 1, 0, 5, distance, index, "", ""),
            ));
        }
    }
    // Verify that the original encodes patches on every history (its default
    // codestream with the patch reference frame differs from patches-off), and
    // that the Rust encoder matches both byte-for-byte.
    let off: Vec<String> = requests
        .iter()
        .map(|request| request.replacen(" s- ", " s- o0,8,0 ", 1))
        .collect();
    let (default_cpp, off_cpp) = (
        super::original_observations(&requests),
        super::original_observations(&off),
    );
    for ((request, default_cpp), off_cpp) in requests.iter().zip(&default_cpp).zip(&off_cpp) {
        assert_ne!(
            output_bytes(default_cpp),
            output_bytes(off_cpp),
            "the original codes patches: {request}"
        );
    }
    compare_admitted("lossy-text-patches-off", off);
    compare_admitted("lossy-text-default", requests);
}

/// One lossy history with several extra channels: an optional alpha channel
/// from the basic info (interleaved, or index 0 of `infos` as a separate
/// plane), and the channels of `infos` (type, bits) set with
/// JxlEncoderSetExtraChannelInfo and filled with
/// JxlEncoderSetExtraChannelBuffer. 8-bit input.
#[expect(clippy::too_many_arguments, reason = "one argument per history field")]
fn extra_channels_history(
    xsize: usize,
    ysize: usize,
    gray: bool,
    interleaved_alpha: bool,
    infos: &[(u32, u32)],
    distance: f32,
    variant: usize,
    extra_settings: &str,
) -> String {
    let color_channels = if gray { 1 } else { 3 };
    let channels = color_channels + usize::from(interleaved_alpha);
    let alpha = if interleaved_alpha { 1 } else { 0 };
    let num_ec = alpha + infos.len();
    let mut script = format!("Bw:{xsize},h:{ysize},ec:{num_ec}");
    if interleaved_alpha {
        script.push_str(",ab:8");
    }
    if gray {
        script.push_str(",c:1");
    }
    // JxlEncoderSetExtraChannelBuffer requires a set color encoding.
    script.push_str(&format!(" G{}", u8::from(gray)));
    let spot = [bits(1.0), bits(0.25), 0, bits(0.5)];
    for (k, &(ec_type, ec_bits)) in infos.iter().enumerate() {
        script.push_str(&format!(
            " K{},{ec_type},{ec_bits},0,0,0,0,{},{},{},{}",
            alpha + k,
            spot[0],
            spot[1],
            spot[2],
            spot[3]
        ));
    }
    script.push_str(&format!(" s- d0,{}{extra_settings}", bits(distance)));
    script.push_str(&format!(
        " a0,{channels},2,0,0,{},{},{xsize},{ysize}",
        xsize * ysize * channels,
        1 + variant % 4 + 16 * (2 + variant % 2)
    ));
    for k in 0..infos.len() {
        script.push_str(&format!(
            " E0,1,2,0,0,{},{},{},{xsize},{ysize}",
            xsize * ysize,
            alpha + k,
            1 + (variant + k) % 4 + 16 * (2 + (variant + k) % 2)
        ));
    }
    format!(
        "{script} Z {}",
        output_schedule(xsize * ysize * (channels + infos.len()) * 4 + 2048)
    )
}

/// Encoder step 4, remaining extra-channel types: depth, spot color,
/// selection mask, thermal, CFA, optional and a second alpha channel, up to
/// four extra channels, beside interleaved or separate alpha, one-shot and
/// streaming, lossless and lossy.
#[test]
fn public_encoder_lossy_vardct_extra_channel_types_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let sets: [(bool, &[(u32, u32)]); 6] = [
        (true, &[(1, 8), (2, 8)]),
        (false, &[(6, 10)]),
        (false, &[(0, 8), (3, 8)]),
        (true, &[(0, 8)]),
        (true, &[(5, 8), (6, 8), (1, 12)]),
        (false, &[(2, 1)]),
    ];
    let mut requests = Vec::new();
    for (index, &(xsize, ysize)) in [(1, 1), (9, 17), (63, 129), (257, 255), (768, 768)]
        .iter()
        .enumerate()
    {
        for (k, &(interleaved, infos)) in sets.iter().enumerate() {
            let variant = index * 6 + k;
            let settings = match variant % 5 {
                3 => format!(" D0,0,{}", bits(1.0)),
                _ => String::new(),
            };
            requests.push(run(
                0,
                0,
                &extra_channels_history(
                    xsize,
                    ysize,
                    variant % 2 == 1,
                    interleaved,
                    infos,
                    [1.0, 0.5, 2.9, 1.5][variant % 4],
                    variant,
                    &settings,
                ),
            ));
        }
    }
    compare_admitted("extra-channel-types", requests);
}

// encoder streaming
/// The external output processor of the original
/// JxlEncoderOutputProcessorWrapper: GetBuffer through the caller's buffers
/// (and internal buffers when a caller buffer is too small or the position
/// is ahead of the processor's), ReleaseBuffer with and without seek
/// support, Seek, SetFinalizedPosition, FlushOutput and
/// AppendBufferToExternalProcessor, stop requests (null buffers and size 0)
/// and seeks before the finalized position. Every callback the wrapper makes
/// is compared in order (`r`), with the caller's file.
#[test]
fn public_encoder_output_wrapper_external_processor_matches_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let mut requests = vec![
        "epub-wrap E0,0,0,0 P r F P r".to_string(),
        "epub-wrap E0,2,0,0 G1,4,3,1 F P r".into(),
        "epub-wrap E4,2,0,0 G1,4,3,1 r D20,2 r F P r".into(),
        "epub-wrap E0,1,0,0 D9,1 k4 D3,2 r F r K2 K12 F r P".into(),
        "epub-wrap E4,1,0,0 D9,1 k4 D3,2 r F r K2 K12 F r P".into(),
        "epub-wrap E0,0,0,0 H8,20,3 r F H16,0,4 F P r".into(),
        "epub-wrap E4,3,0,0 H8,200,3 r F H16,90,4 F P r".into(),
        "epub-wrap E0,2,2,0 D9,1 D9,2 r P F r".into(),
        "epub-wrap E4,2,2,1 D9,1 D9,2 r P F r".into(),
        "epub-wrap E0,3,1,0 G4,4,3,1 r P".into(),
        "epub-wrap E4,0,3,1 H8,20,3 r F P r".into(),
        "epub-wrap A8 E0,0,0,0 D9,1 r P".into(),
    ];
    let mut seed = 0xE57Au64;
    let mut next = |bound: u64| super::next(&mut seed) % bound;
    for _ in 0..800 {
        let count = 6 + next(13) as usize;
        let mask = if next(2) == 0 { 0 } else { 4 };
        let stop = if next(4) == 0 { 1 + next(12) } else { 0 };
        let mut ops = vec![format!("E{mask},{},{stop},{}", next(4), next(2))];
        for _ in 0..count {
            ops.push(match next(11) {
                0 | 1 => format!("G{},{},{},{}", next(7), next(25), next(31), next(9)),
                2 => format!("R{},{},{},{}", 1 + next(6), next(25), next(31), next(9)),
                3 | 4 => format!("D{},{}", next(31), next(9)),
                5 => format!("k{}", next(11)),
                6 => format!("K{}", next(60)),
                7 => format!("H{},{},{}", 1 + next(12), next(21), next(9)),
                8 => "F".into(),
                9 => "r".into(),
                _ => "P".into(),
            });
        }
        ops.push("F".into());
        ops.push("P".into());
        ops.push("r".into());
        requests.push(format!("epub-wrap {}", ops.join(" ")));
    }
    // A history in which a buffer's release fails inside AppendData or a
    // buffer's destructor trips the destructor's JXL_DASSERT, which the
    // release reference compiles out and the checked profile keeps
    // (`JxlOutputProcessorBuffer`'s Drop). Such debug-only aborts are outside
    // the parity contract (CONTRIBUTING, "Oracle comparisons use the source's
    // release status behavior"): with debug assertions those histories are
    // counted and left out; without them every history is compared.
    let total = requests.len();
    if cfg!(debug_assertions) {
        requests.retain(|request| {
            let request = request.clone();
            let result = std::panic::catch_unwind(move || {
                let mut args = request.split_whitespace();
                args.next();
                driver::observe_wrapper(&mut args)
            });
            if let Err(payload) = &result {
                let message = payload
                    .downcast_ref::<&str>()
                    .map(|m| m.to_string())
                    .or_else(|| payload.downcast_ref::<String>().cloned())
                    .unwrap_or_default();
                assert_eq!(
                    message, "assertion failed: result.is_ok()",
                    "only the release assertion"
                );
            }
            result.is_ok()
        });
    }
    println!(
        "external-processor wrapper: {} of {total} histories compared; {} trip the debug-only \
         release assertion",
        requests.len(),
        total - requests.len()
    );
    super::compare(requests);
}

/// One lossy history of [`lossy_history`] whose output goes to an external
/// output processor (`processor`, an `w` operation) set after CloseInput or,
/// with `early`, before the frame is added, and flushed with FlushInput.
#[expect(clippy::too_many_arguments, reason = "One history's fields")]
fn processor_history(
    xsize: usize,
    ysize: usize,
    gray: bool,
    type_index: usize,
    content: usize,
    distance: f32,
    variant: usize,
    extra_settings: &str,
    processor: &str,
    early: bool,
) -> String {
    let history = lossy_history(
        xsize,
        ysize,
        gray,
        type_index,
        content,
        distance,
        variant,
        "",
        extra_settings,
    );
    let (input, _) = history.split_once(" Z ").unwrap();
    if early {
        let (setup, frame) = input.rsplit_once(" a0,").unwrap();
        format!("{setup} {processor} a0,{frame} Z i r S")
    } else {
        format!("{input} Z {processor} i r S")
    }
}

/// Every history of an admitted processor family must match without
/// admission, and the original must encode it: FlushInput succeeds and the
/// processor received bytes.
fn compare_admitted_processor(family: &str, requests: Vec<String>) {
    let count = requests.len();
    let originals = original_runs_and_probes(&requests);
    for (request, cpp) in requests.iter().zip(&originals.runs) {
        assert!(
            cpp.contains(" i:0/0 r:0;") && !cpp.contains(";0,0,0;"),
            "the original encodes the history: {request}"
        );
    }
    let exact = compare_counted_with(family, requests, Some(originals));
    assert_eq!(exact, count, "{family}: every admitted history is exact");
}

/// JxlEncoderSetOutputProcessor and JxlEncoderFlushInput for one-shot and
/// streaming frames (output modes 0 and 1, every buffering value), with and
/// without seek support and with every buffer schedule; the processor call
/// sequence and the written file are compared exactly. The output-mode
/// comparison of encode_test (OutputModeComparisonTest) at the admitted
/// effort 7: modes 0 and 1 of the same image through the processor.
#[test]
fn public_encoder_output_processor_matches_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let cases = [
        (63, 129, -1, -1),
        (512, 1024, 3, -1),
        (768, 768, -1, -1),
        (768, 768, -1, 1),
        (768, 769, 0, -1),
        (1031, 517, 3, -1),
        (1031, 517, 2, 0),
        (2049, 300, 1, 1),
        (2049, 300, 2, -1),
        (1024, 1024, -1, 0),
        (1024, 1024, -1, 1),
        (1000, 700, 3, 0),
    ];
    let mut requests = Vec::new();
    for (index, &(xsize, ysize, buffering, output_mode)) in cases.iter().enumerate() {
        for gray in [false, true] {
            let variant = index * 2 + usize::from(gray);
            let mut settings = String::new();
            if buffering != -1 {
                settings.push_str(&format!(" o0,34,{buffering}"));
            }
            if output_mode != -1 {
                settings.push_str(&format!(" o0,40,{output_mode}"));
            }
            let mask = if variant % 3 == 1 { 4 } else { 0 };
            let schedule = variant % 4;
            // Small buffers make one callback pair per byte: keep them to
            // the smaller images.
            let schedule = if schedule == 1 && xsize * ysize > 600_000 {
                3
            } else {
                schedule
            };
            requests.push(run(
                0,
                0,
                &processor_history(
                    xsize,
                    ysize,
                    gray,
                    variant % 4,
                    1 + variant % 4,
                    [1.0, 2.0, 0.5, 1.5][variant % 4],
                    variant,
                    &settings,
                    &format!("w{mask},{schedule},0,0"),
                    variant % 5 == 2,
                ),
            ));
        }
    }
    compare_admitted_processor("output-processor", requests);
}

/// Rejections and stops of the output processor: missing callbacks, a
/// processor after ProcessOutput and ProcessOutput after a processor,
/// FlushInput without a processor, stop requests at different callback
/// counts (null buffers and size 0), FlushInput before CloseInput (the
/// frame is not the last: an admission result after an exact prefix), a
/// frame after FlushInput, Reset, and a custom memory manager.
#[test]
fn public_encoder_output_processor_rejections_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let image = "Bw:64,h:40 G0 s- d0,1065353216 a0,3,2,0,0,7680,4,64,40";
    let large = "Bw:800,h:800 G0 s- d0,1065353216 a0,3,2,0,0,1920000,4,800,800";
    let mut requests = Vec::new();
    for mask in [1, 2, 3, 4, 8, 12, 15] {
        requests.push(run(0, 0, &format!("{image} Z w{mask},0,0,0 i r S")));
    }
    for script in [
        format!("{image} Z p0 w0,0,0,0 S p64"),
        format!("{image} Z w0,0,0,0 p64 i r"),
        format!("{image} Z i p4096"),
        format!("i {image} Z w0,0,0,0 i i r S"),
        format!("{image} w0,2,0,0 Z i r a0,3,2,0,0,7680,4,64,40 i r S"),
        format!("{image} Z w0,0,0,0 x Bw:64,h:40 G0 s- a0,3,2,0,0,7680,4,64,40 Z p4096 S"),
        format!("{image} Z w0,0,0,0 x Bw:64,h:40 G0 s- a0,3,2,0,0,7680,4,64,40 Z w4,2,0,0 i r S"),
        format!("{image} w0,0,0,0 i r S"),
        format!("{image} F w4,0,0,0 i r S"),
    ] {
        requests.push(run(0, 0, &script));
    }
    for (stop, kind) in [(1, 0), (1, 1), (2, 0), (3, 1), (5, 0), (9, 1), (40, 0)] {
        for (mask, schedule) in [(0, 2), (4, 2), (0, 3), (4, 0)] {
            requests.push(run(
                0,
                0,
                &format!("{image} Z w{mask},{schedule},{stop},{kind} i r i r S"),
            ));
        }
        requests.push(run(
            0,
            0,
            &format!("{large} o0,34,3 Z w0,2,{stop},{kind} i r S"),
        ));
        requests.push(run(
            0,
            0,
            &format!("{large} o0,34,3 Z w4,3,{stop},{kind} i r S"),
        ));
    }
    requests.push(run(1, 0, &format!("{image} Z w0,0,0,0 i r S")));
    compare("output-processor-rejections", requests);
}

/// encode_test's ChunkedFrameAdapterRectBounds: the input source of a
/// buffer-backed adapter hands out no data from outside its image, whatever
/// rectangle it is asked for, including rectangles whose end does not fit
/// in size_t and a missing extra channel; and further sizes and channels.
#[test]
fn public_encoder_chunked_frame_adapter_rect_bounds_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let max = usize::MAX;
    let mut requests = vec![format!(
        "epub-rect 5 3 3 1 c0,0,5,3 c4,2,1,1 e0,0,0,5,3 c1,0,5,1 c0,1,1,3 c5,0,1,1 c0,3,1,1 \
         c2,0,{max},1 c0,2,1,{max} e0,0,1,5,3 e1,0,0,1,1"
    )];
    let mut seed = 0x5EC7u64;
    let mut next = |bound: u64| super::next(&mut seed) % bound;
    for _ in 0..200 {
        let (xs, ys) = (1 + next(9) as usize, 1 + next(9) as usize);
        let channels = [1, 2, 3, 4][next(4) as usize];
        let extra = next(3);
        let mut ops = Vec::new();
        for _ in 0..12 {
            let mut values = [0u64; 5];
            for value in &mut values {
                *value = match next(8) {
                    0 => max as u64,
                    1 => (max - 1) as u64,
                    _ => next(12),
                };
            }
            let [a, b, c, d, e] = values;
            if next(3) == 0 {
                ops.push(format!("e{},{b},{c},{d},{e}", a % 4));
            } else {
                ops.push(format!("c{a},{b},{c},{d}"));
            }
        }
        requests.push(format!(
            "epub-rect {xs} {ys} {channels} {extra} {}",
            ops.join(" ")
        ));
    }
    super::compare(requests);
}

/// One JxlEncoderAddChunkedFrame history: basic info, color encoding,
/// `thermal` thermal extra channels beside an optional interleaved alpha
/// channel, settings, then the frame from a recording source with `pad`
/// bytes after each row and the format's `align` (ignored by the encoder).
/// Without `processor` the frame is copied and written through ProcessOutput;
/// with it, the processor is set first and the frame is encoded from the
/// source within AddChunkedFrame.
#[expect(clippy::too_many_arguments, reason = "One history's fields")]
fn chunked_history(
    xsize: usize,
    ysize: usize,
    gray: bool,
    alpha: bool,
    thermal: usize,
    type_index: usize,
    content: usize,
    distance: f32,
    variant: usize,
    settings: &str,
    processor: Option<&str>,
) -> String {
    let (data_type, _, depth) = LOSSY_TYPES[type_index];
    let color_channels = if gray { 1 } else { 3 };
    let channels = color_channels + usize::from(alpha);
    let num_ec = usize::from(alpha) + thermal;
    let mut info = format!("Bw:{xsize},h:{ysize}{depth}");
    if num_ec > 0 {
        info.push_str(&format!(",ec:{num_ec}"));
    }
    if alpha {
        info.push_str(ALPHA_DEPTHS[type_index]);
    }
    if gray {
        info.push_str(",c:1");
    }
    let mut script = format!("{info} G{}", u8::from(gray));
    for k in 0..thermal {
        script.push_str(&format!(" K{},6,8,0,0,0,0,0,0,0,0", usize::from(alpha) + k));
    }
    script.push_str(&format!(" s- d0,{}{settings}", bits(distance)));
    if let Some(processor) = processor {
        script.push_str(&format!(" {processor}"));
    }
    let endianness = variant % 3;
    let align = [0, 1, 4, 16, 128][variant % 5];
    let pad = [0, 3, 0, 8, 1][variant % 5];
    let content = content + 16 * usize::from(alpha) * (1 + variant % 3);
    script.push_str(&format!(
        " c0,1,{channels},{data_type},{endianness},{align},{content},{xsize},{ysize},{pad},0,2,{num_ec}"
    ));
    let encoded_bound = xsize * ysize * (channels + thermal) * 4 + 2048;
    match processor {
        Some(_) => format!("{script} Z r S"),
        None => format!("{script} Z {} S", output_schedule(encoded_bound)),
    }
}

/// Every history of an admitted chunked family must match without
/// admission, and the original must encode it.
fn compare_admitted_chunked(family: &str, requests: Vec<String>) {
    let count = requests.len();
    let originals = original_runs_and_probes(&requests);
    for (request, cpp) in requests.iter().zip(&originals.runs) {
        let encoded = if cpp.contains(" r:0;") {
            !cpp.contains(";0,0,0;")
        } else {
            cpp.rsplit(" p:").next().unwrap_or("").starts_with("0,")
                && !output_bytes(cpp).is_empty()
        };
        assert!(
            cpp.contains(" c:0;") && encoded,
            "the original encodes the history: {request}"
        );
    }
    let exact = compare_counted_with(family, requests, Some(originals));
    assert_eq!(exact, count, "{family}: every admitted history is exact");
}

/// JxlEncoderAddChunkedFrame with input callbacks: the callback-backed
/// JxlEncoderChunkedFrameAdapter, its CopyBuffers through CopyFromBuffer
/// (buffer mode: the frame is copied in AddChunkedFrame), and, with an
/// output processor, encoding straight from the callbacks (CopyColorChannels
/// and CopyExtraChannels per DC group of the streaming encode, the opaque
/// alpha check of ProcessOneEnqueuedInput). Every callback of the source and
/// of the processor is compared in order. One-shot and streaming sizes,
/// every buffering value, gray and RGB, interleaved alpha, thermal extra
/// channels (at most four extra channels in all: level 5; more need level 10
/// and a container), every sample type, row padding and an ignored
/// alignment.
#[test]
fn public_encoder_chunked_frame_matches_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let cases: [(usize, usize, i32, bool, usize); 12] = [
        (1, 1, -1, false, 0),
        (17, 19, -1, true, 0),
        (63, 129, 0, false, 2),
        (257, 259, 2, true, 3),
        (257, 259, -1, false, 4),
        (512, 1024, 3, false, 0),
        (768, 768, -1, false, 0),
        (768, 768, 1, true, 1),
        (1031, 517, 3, false, 0),
        (1031, 517, 2, false, 2),
        (2049, 300, 0, false, 0),
        (1024, 1024, 3, true, 0),
    ];
    let mut requests = Vec::new();
    for (index, &(xsize, ysize, buffering, alpha, thermal)) in cases.iter().enumerate() {
        for gray in [false, true] {
            let variant = index * 2 + usize::from(gray);
            let type_index = if alpha { variant % 2 } else { variant % 4 };
            let settings = if buffering == -1 {
                String::new()
            } else {
                format!(" o0,34,{buffering}")
            };
            for streaming in [false, true] {
                let mask = if variant % 3 == 1 { 4 } else { 0 };
                let schedule = if xsize * ysize > 300_000 {
                    [0, 2, 3][variant % 3]
                } else {
                    variant % 4
                };
                let processor = format!("w{mask},{schedule},0,0");
                requests.push(run(
                    0,
                    0,
                    &chunked_history(
                        xsize,
                        ysize,
                        gray,
                        alpha,
                        thermal,
                        type_index,
                        1 + variant % 4,
                        [1.0, 2.0, 0.5, 1.5][variant % 4],
                        variant,
                        &settings,
                        streaming.then_some(processor.as_str()),
                    ),
                ));
            }
        }
    }
    compare_admitted_chunked("chunked-frame", requests);
}

/// Rejections of chunked input: a callback that returns null at each data
/// request (CopyBuffers fails with an API error in buffer mode; the frame
/// encode fails in streaming mode), a chunked frame before the basic info,
/// after CloseInput, gray input for an RGB image, and a frame that is not the
/// last in buffer mode (an admission result after an exact prefix, with the
/// original's evidence at ProcessOutput).
#[test]
fn public_encoder_chunked_frame_rejections_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let setup = "Bw:64,h:40,ec:2,ab:8 G0 K1,6,8,0,0,0,0,0,0,0,0 s- d0,1065353216";
    let big = "Bw:800,h:800 G0 s- d0,1065353216 o0,34,2";
    let mut requests = Vec::new();
    for fail in 1..=4 {
        requests.push(run(
            0,
            0,
            &format!("{setup} c0,1,4,2,0,0,4,64,40,0,{fail},2,2 Z p4096 S"),
        ));
        requests.push(run(
            0,
            0,
            &format!("{setup} w0,0,0,0 c0,1,4,2,0,0,4,64,40,0,{fail},2,2 Z r S"),
        ));
    }
    for fail in [1, 2, 3, 5, 9, 13] {
        requests.push(run(
            0,
            0,
            &format!("{big} w4,0,0,0 c0,1,3,2,0,0,4,800,800,0,{fail},2,0 Z r S"),
        ));
    }
    for script in [
        "s- c0,1,3,2,0,0,4,8,8,0,0,2,0 S".to_string(),
        "Bw:8,h:8 s- Z c0,1,3,2,0,0,4,8,8,0,0,2,0 S".into(),
        "Bw:8,h:8 s- c0,1,1,2,0,0,4,8,8,0,0,2,0 S".into(),
        "Bw:8,h:8,c:1 s- c0,1,3,2,0,0,4,8,8,0,0,2,0 S".into(),
        "Bw:8,h:8 G0 s- c0,0,3,2,0,0,4,8,8,0,0,2,0 S p4096".into(),
        "Bw:8,h:8 G0 s- w0,0,0,0 c0,1,3,2,0,0,4,8,8,0,0,2,0 c0,1,3,2,0,0,4,8,8,0,0,2,0 r S".into(),
    ] {
        requests.push(run(0, 0, &script));
    }
    compare("chunked-frame-rejections", requests);
}

/// The admitted instances of encode_test's EncoderStreamingTest suite
/// (OutputCallback, ChunkedFrame, ChunkedAndOutputCallback): each parameter
/// set without a container (level 10), multiple frames and fast lossless,
/// whose histories are outside the admitted profile; output modes 0 and 1
/// (mode 2 is a container); with and without seeking, large and small
/// buffers, extra channels, alpha in the color buffer, one group (17x19 rows
/// aligned to 128) or several (257x259). Each test's non-streaming reference
/// encode is a history too. The test's RandomFill content is replaced by the
/// drivers' noise content (content 3), which both drivers generate.
#[test]
fn public_encoder_streaming_suite_instances_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    // encoder container: the instances with five extra channels need level
    // 10 and so a container; they are exact since the container port.
    let requests = streaming_suite_requests(&[0, 1], false);
    let count = requests.len();
    let exact = compare_counted("streaming-suite", requests);
    assert_eq!(
        exact, count,
        "streaming-suite: every admitted instance is exact"
    );
}

/// The histories of encode_test's EncoderStreamingTest instances for the
/// given output modes, without (or only with, `container`) the use_container
/// bit; multiple frames and fast lossless are outside the admitted profile.
fn streaming_suite_requests(modes: &[i32], container_only: bool) -> Vec<String> {
    let mut requests = Vec::new();
    for bitmask in 0..256usize {
        let (container, large, multiple, fast_lossless) = (
            bitmask & 1 != 0,
            bitmask & 2 != 0,
            bitmask & 4 != 0,
            bitmask & 8 != 0,
        );
        let (seek, extra, alpha, onegroup) = (
            bitmask & 16 != 0,
            bitmask & 32 != 0,
            bitmask & 64 != 0,
            bitmask & 128 != 0,
        );
        if container != container_only || multiple || fast_lossless {
            continue;
        }
        for &mode in modes {
            let (xsize, ysize): (usize, usize) = if onegroup { (17, 19) } else { (257, 259) };
            let align: usize = if onegroup { 128 } else { 0 };
            let channels = if alpha { 4 } else { 3 };
            let thermal = if extra { 5 } else { 0 };
            let num_ec = thermal + usize::from(alpha);
            let mut info = format!("Bw:{xsize},h:{ysize}");
            if num_ec > 0 {
                info.push_str(&format!(",ec:{num_ec}"));
            }
            if alpha {
                info.push_str(",ab:8");
            }
            let mut setup = format!("{info} G0");
            for i in 0..thermal {
                setup.push_str(&format!(" K{i},6,8,0,0,0,0,0,0,0,0"));
            }
            let settings = |streaming: bool| {
                format!(
                    " s- o0,34,{} o0,40,{mode} o0,38,0{}",
                    if streaming { 2 } else { 0 },
                    if container { " L10" } else { "" }
                )
            };
            let row = xsize * channels;
            let stride = if align > 1 && !row.is_multiple_of(align) {
                row + align - row % align
            } else {
                row
            };
            let size = stride * (ysize - 1) + row;
            let ec_row = xsize;
            let ec_stride = if align > 1 && !ec_row.is_multiple_of(align) {
                ec_row + align - ec_row % align
            } else {
                ec_row
            };
            let ec_size = ec_stride * (ysize - 1) + ec_row;
            let mut frame = format!("a0,{channels},2,0,{align},{size},3,{xsize},{ysize}");
            for ec in 0..thermal {
                frame.push_str(&format!(
                    " E0,1,2,0,{align},{ec_size},{ec},3,{xsize},{ysize}"
                ));
            }
            let chunked = format!(
                "c0,1,{channels},2,0,{align},3,{xsize},{ysize},{},0,2,{num_ec}",
                stride - row
            );
            let processor = format!(
                "w{},{},0,0",
                if seek { 0 } else { 4 },
                if large { 0 } else { 1 }
            );
            let bound = output_schedule(xsize * ysize * (channels + thermal) * 4 + 2048);
            // The non-streaming reference encode.
            requests.push(run(
                0,
                0,
                &format!("{setup}{} {frame} Z {bound}", settings(false)),
            ));
            // OutputCallback.
            requests.push(run(
                0,
                0,
                &format!("{setup}{} {frame} Z {processor} i r", settings(true)),
            ));
            // ChunkedFrame.
            requests.push(run(
                0,
                0,
                &format!("{setup}{} {chunked} {bound}", settings(true)),
            ));
            // ChunkedAndOutputCallback.
            requests.push(run(
                0,
                0,
                &format!("{setup}{} {processor} {chunked} r", settings(true)),
            ));
        }
    }
    requests
}

/// The gate histories of encoder step 2 for one size: d1.0 and d2.0, gray
/// and RGB, serial, each in buffer mode (ProcessOutput) and through an output
/// processor (FlushInput), rotating the buffering values -1 to 3, the
/// output modes -1 (resolved at queue time), 1 and 0, and the processor's
/// seek support so that each size covers every buffering value, both output
/// modes and both processor kinds. Buffer mode takes chunks of at most 4 MiB, so
/// that an observation stays a few times the codestream's size.
fn gate_histories(xsize: usize, ysize: usize, seed: usize) -> Vec<String> {
    let mut requests = Vec::new();
    let mut k = seed;
    for distance in [1.0f32, 2.0] {
        for gray in [false, true] {
            for processor in [false, true] {
                let buffering = [-1, 0, 1, 2, 3][k % 5];
                let mut settings = if buffering == -1 {
                    String::new()
                } else {
                    format!(" o0,34,{buffering}")
                };
                // JXL_ENC_FRAME_SETTING_OUTPUT_MODE: -1 resolves buffering 3
                // to output mode 1 at queue time, the default 0 does not.
                settings.push_str(&format!(" o0,40,{}", [-1, 1, 0][k % 3]));
                let history =
                    lossy_history(xsize, ysize, gray, k % 4, 4, distance, k, "", &settings);
                let (input, _) = history.split_once(" Z ").unwrap();
                let chunk = 4 << 20;
                let count = (xsize * ysize * if gray { 1 } else { 3 }).div_ceil(chunk) + 1;
                let output = if processor {
                    format!("w{},0,0,0 i r", if k.is_multiple_of(2) { 0 } else { 4 })
                } else {
                    vec![format!("p{chunk}"); count].join(" ")
                };
                requests.push(run(0, 0, &format!("{input} Z {output}")));
                k += 1;
            }
        }
    }
    requests
}

/// Every gate history must match without admission, and the original must
/// encode it, in buffer or processor mode.
fn compare_gate(family: &str, requests: Vec<String>) {
    let count = requests.len();
    let originals = original_runs_and_probes(&requests);
    for (request, cpp) in requests.iter().zip(&originals.runs) {
        let encoded = if request.contains(" i r") {
            cpp.contains(" i:0/0 r:0;") && !cpp.contains(";0,0,0;")
        } else {
            cpp.rsplit(" p:").next().unwrap_or("").starts_with("0,")
        };
        assert!(encoded, "the original encodes the history: {request}");
    }
    let exact = compare_counted_with(family, requests, Some(originals));
    assert_eq!(exact, count, "{family}: every gate history is exact");
}

// Encoder step 2's gate: the histories of `gate_histories` for each size,
// unchanged (seed 0, 3 and 6 for 768x768, 1024x1024 and 2048x1536, 1 for
// 2049x2049, 2 for 4000x3000; eight histories each, distance 1.0 first),
// one test per size at 768 and 1024, per pair of histories at 2048x1536 and
// 2049x2049, and per history at 4000x3000. Together they compare the same
// histories as one test over all sizes; the parts let the check's partitions
// spread them over shards (a 4000x3000 history takes the sanitized
// original about 20 minutes).
fn streaming_gate_part(
    family: &str,
    size: (usize, usize),
    seed: usize,
    part: std::ops::Range<usize>,
) {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let histories = gate_histories(size.0, size.1, seed);
    assert_eq!(histories.len(), 8, "the gate's eight histories per size");
    compare_gate(family, histories[part].to_vec());
}

macro_rules! streaming_gate_parts {
    ($($name:ident: $family:literal, $size:expr, $seed:expr, $part:expr;)*) => {
        $(
            #[test]
            fn $name() {
                streaming_gate_part($family, $size, $seed, $part);
            }
        )*
    };
}

streaming_gate_parts! {
    public_encoder_streaming_gate_768_matches_original: "streaming-gate-768", (768, 768), 0, 0..8;
    public_encoder_streaming_gate_1024_matches_original: "streaming-gate-1024", (1024, 1024), 3, 0..8;
    public_encoder_streaming_gate_2048x1536_h0_h1_matches_original: "streaming-gate-2048x1536-h0-h1", (2048, 1536), 6, 0..2;
    public_encoder_streaming_gate_2048x1536_h2_h3_matches_original: "streaming-gate-2048x1536-h2-h3", (2048, 1536), 6, 2..4;
    public_encoder_streaming_gate_2048x1536_h4_h5_matches_original: "streaming-gate-2048x1536-h4-h5", (2048, 1536), 6, 4..6;
    public_encoder_streaming_gate_2048x1536_h6_h7_matches_original: "streaming-gate-2048x1536-h6-h7", (2048, 1536), 6, 6..8;
    public_encoder_streaming_gate_2049_h0_h1_matches_original: "streaming-gate-2049-h0-h1", (2049, 2049), 1, 0..2;
    public_encoder_streaming_gate_2049_h2_h3_matches_original: "streaming-gate-2049-h2-h3", (2049, 2049), 1, 2..4;
    public_encoder_streaming_gate_2049_h4_h5_matches_original: "streaming-gate-2049-h4-h5", (2049, 2049), 1, 4..6;
    public_encoder_streaming_gate_2049_h6_h7_matches_original: "streaming-gate-2049-h6-h7", (2049, 2049), 1, 6..8;
    public_encoder_streaming_gate_4000x3000_h0_matches_original: "streaming-gate-4000x3000-h0", (4000, 3000), 2, 0..1;
    public_encoder_streaming_gate_4000x3000_h1_matches_original: "streaming-gate-4000x3000-h1", (4000, 3000), 2, 1..2;
    public_encoder_streaming_gate_4000x3000_h2_matches_original: "streaming-gate-4000x3000-h2", (4000, 3000), 2, 2..3;
    public_encoder_streaming_gate_4000x3000_h3_matches_original: "streaming-gate-4000x3000-h3", (4000, 3000), 2, 3..4;
    public_encoder_streaming_gate_4000x3000_h4_matches_original: "streaming-gate-4000x3000-h4", (4000, 3000), 2, 4..5;
    public_encoder_streaming_gate_4000x3000_h5_matches_original: "streaming-gate-4000x3000-h5", (4000, 3000), 2, 5..6;
    public_encoder_streaming_gate_4000x3000_h6_matches_original: "streaming-gate-4000x3000-h6", (4000, 3000), 2, 6..7;
    public_encoder_streaming_gate_4000x3000_h7_matches_original: "streaming-gate-4000x3000-h7", (4000, 3000), 2, 7..8;
}

// Thin shapes (ADR-0027, amendment 2026-11-17): the gate's eight histories
// (seed 2, as at 4000x3000) at sizes that cross one threshold each with a
// fraction of the pixels of the large sizes. 2049x257 and 257x2049 cross one
// DC-group boundary in one direction (9x2 and 2x9 AC groups); 4097x9 and
// 9x4097 have three DC groups in a row and a side above 2^12, which no other
// whole encode has. The 2048x1536 and 4000x3000 parts run in the deep tier
// (tools/check.py DEEP_TESTS); these run with every nightly.
streaming_gate_parts! {
    public_encoder_streaming_gate_2049x257_matches_original: "streaming-gate-2049x257", (2049, 257), 2, 0..8;
    public_encoder_streaming_gate_257x2049_matches_original: "streaming-gate-257x2049", (257, 2049), 2, 0..8;
    public_encoder_streaming_gate_4097x9_matches_original: "streaming-gate-4097x9", (4097, 9), 2, 0..8;
    public_encoder_streaming_gate_9x4097_matches_original: "streaming-gate-9x4097", (9, 4097), 2, 0..8;
}

// end encoder streaming

// encoder runners (encoder step 13)
/// JxlEncoderSetParallelRunner's own contract: a null runner
/// (encode_test's DefaultParallelRunnerTest), a second call
/// (JXL_ENC_ERR_API_USAGE, the first runner stays), Reset removing the pool,
/// the pool's allocation through a custom manager with its log and with
/// every allocation failing in turn (JXL_ENC_ERR_OOM), and encodes with a
/// null runner and with a runner set again after Reset.
#[test]
fn public_encoder_parallel_runner_setter_matches_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let frame = lossy_history(17, 9, false, 0, 4, 1.0, 0, "", "");
    let mut requests = vec![
        run(0, 0, "@0 S"),
        run(0, 0, "@0 @0 e S"),
        run(0, 0, "@t2 @r2 e S x S @r1 S @t1 S"),
        run(1, 0, "@0 S x @t1 @r1"),
        run(0, 0, &format!("@0 {frame}")),
        run(0, 0, &format!("@t2 {frame} x @r2 {frame}")),
        run(0, 0, &format!("{frame} x @t4 {frame}")),
    ];
    for fail in 1..=4 {
        requests.push(run(1, fail, "@0 @0 x @r2 S"));
    }
    // The null runner and the runners after Reset change no byte of the
    // encodes above: each equals the same frame's runner-free history.
    compare("parallel-runner-setter", requests);
}

/// The gate's smoke part, with every runner configuration: multi-group
/// one-shot lossy frames (several tiles and groups, the AR heuristics with
/// the decoder in the loop at d1.0 and d2.0), a frame with alpha (the
/// modular extra-channel streams, also of a single group), and a streaming
/// frame (16 groups in one DC group). The families' own runner gates (`runners` modules) repeat every
/// corpus history; this test keeps a small sample of each schedule in every
/// run.
#[test]
fn public_encoder_runners_multi_group_smoke_matches_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();
    let requests = vec![
        run(0, 0, &lossy_history(600, 300, false, 0, 4, 1.0, 0, "", "")),
        run(0, 0, &lossy_history(520, 300, true, 1, 3, 2.0, 1, "", "")),
        run(0, 0, &lossy_history(300, 520, false, 0, 2, 0.5, 2, "", "")),
        run(
            0,
            0,
            &alpha_history(520, 300, false, 0, 4, 2, 1.0, 0, false, "", ""),
        ),
        run(0, 0, &lossy_history(1024, 800, false, 0, 4, 1.0, 0, "", "")),
        // A single group with alpha: the modular streams of one group.
        run(
            0,
            0,
            &alpha_history(200, 150, false, 0, 4, 2, 1.0, 1, false, "", ""),
        ),
    ];
    runner_gate(&RUNNERS, || compare_admitted("runners-smoke", requests));
}

/// The runner gates of this file's encoding families: each test repeats the
/// family test of the same name under [`runner_gate`].
///
/// Upstream cases of step 13. encode_test's DefaultParallelRunnerTest is in
/// `public_encoder_parallel_runner_setter_matches_original`. jxl_test's
/// RoundtripD2Consistent encodes 48..41x15 crops at effort 7 with an 8-thread
/// pool and requires two encodes to agree: the gate of the small sizes
/// repeats those sizes with every runner against the original's runner-free
/// bytes, on generated content; the test's own flower crop stays in
/// `tests/parity/encoder_step1.rs` without a runner, because its oracle
/// command calls EncodeImageJXL without a pool. RoundtripLargeConsistent (the
/// whole flower photograph, two 8-thread encodes at once) has no literal
/// case; the streaming gates repeat multi-group frames of that kind with 8
/// threads. RoundtripResample2MT is not applicable: effort 3 with resampling
/// 2 is outside the admitted profiles.
///
mod runners {
    runner_gates! {
        public_encoder_output_processor_matches_original;
        public_encoder_chunked_frame_matches_original;
        public_encoder_lossy_vardct_small_sizes_match_original;
        public_encoder_lossy_vardct_large_sizes_match_original;
        public_encoder_lossy_vardct_d05_and_settings_match_original;
        public_encoder_lossy_vardct_admissions_and_rejections_match_original;
        public_encoder_lossy_vardct_streaming_matches_original;
        public_encoder_lossy_vardct_smoke_matches_original;
        public_encoder_lossy_vardct_alpha_small_sizes_match_original;
        public_encoder_lossy_vardct_alpha_large_sizes_match_original;
        public_encoder_lossy_vardct_alpha_streaming_matches_original;
        public_encoder_lossy_vardct_alpha_variants_match_original;
        public_encoder_lossy_vardct_alpha_settings_match_original;
        public_encoder_lossy_vardct_patches_off_matches_original;
        public_encoder_lossy_vardct_text_like_default_admission_matches_original;
        public_encoder_lossy_vardct_extra_channel_types_match_original;
        public_encoder_streaming_suite_instances_match_original;
        public_encoder_streaming_gate_768_matches_original;
        public_encoder_streaming_gate_1024_matches_original;
        public_encoder_streaming_gate_2048x1536_h0_h1_matches_original;
        public_encoder_streaming_gate_2048x1536_h2_h3_matches_original;
        public_encoder_streaming_gate_2048x1536_h4_h5_matches_original;
        public_encoder_streaming_gate_2048x1536_h6_h7_matches_original;
        public_encoder_streaming_gate_2049_h0_h1_matches_original;
        public_encoder_streaming_gate_2049_h2_h3_matches_original;
        public_encoder_streaming_gate_2049_h4_h5_matches_original;
        public_encoder_streaming_gate_2049_h6_h7_matches_original;
        public_encoder_streaming_gate_4000x3000_h0_matches_original;
        public_encoder_streaming_gate_4000x3000_h1_matches_original;
        public_encoder_streaming_gate_4000x3000_h2_matches_original;
        public_encoder_streaming_gate_4000x3000_h3_matches_original;
        public_encoder_streaming_gate_4000x3000_h4_matches_original;
        public_encoder_streaming_gate_4000x3000_h5_matches_original;
        public_encoder_streaming_gate_4000x3000_h6_matches_original;
        public_encoder_streaming_gate_4000x3000_h7_matches_original;
        public_encoder_streaming_gate_2049x257_matches_original;
        public_encoder_streaming_gate_257x2049_matches_original;
        public_encoder_streaming_gate_4097x9_matches_original;
        public_encoder_streaming_gate_9x4097_matches_original;
    }
}
// end encoder runners

// encoder container
#[path = "encoder_container.rs"]
mod encoder_container;
// end encoder container

// encoder lossless streaming
#[path = "encoder_lossless.rs"]
mod encoder_lossless;
// end encoder lossless streaming

// encoder general modular (issue #114)
#[path = "encoder_modular.rs"]
mod encoder_modular;
// end encoder general modular

// encoder step 4 alpha and extra channels (issue #115)
#[path = "encoder_alpha_extra.rs"]
mod encoder_alpha_extra;
// end encoder step 4 alpha and extra channels

// encoder step 2 streaming VarDCT, PermuteGroups and upstream gates (issue #117)
#[path = "encoder_streaming.rs"]
mod encoder_streaming;
// end encoder step 2 streaming VarDCT

// encoder step 9 progressive encoding (issue #110)
#[path = "encoder_progressive.rs"]
mod encoder_progressive;
// end encoder step 9 progressive encoding

// encoder step 10 animation, layers and multi-frame input (issue #109)
#[path = "encoder_animation.rs"]
mod encoder_animation;
// end encoder step 10 animation, layers and multi-frame input

// encoder steps 11 & 12 brob boxes and JPEG recompression (issues #108 and #107)
#[path = "encoder_jpeg.rs"]
mod encoder_jpeg;

#[path = "encoder_step13.rs"]
mod encoder_step13;
// end encoder steps 11 & 12 brob boxes and JPEG recompression

/// Comprehensive end-to-end public encoder verification (issue #105, retained
/// in pure Rust after retiring `ferrisma-libjxl-abi` in issue #743): runs 28
/// public encoder histories covering every feature of `encode.h` and `stats.h`
/// (lossy VarDCT, lossless Modular, progressive AC/QProgressive/DC, animation,
/// cropping/blending/reference slots, streaming & output processor, chunked
/// input, container & `brob` boxes, lossless JPEG recompression, custom
/// `JxlMemoryManager` & OOM, `JxlEncoderStats*`, `JxlEncoderSetParallelRunner`,
/// `JxlEncoderSetDebugImageCallback`, and all lifecycle/setter/init helpers)
/// through the in-process Rust port against `jxl_oracle`, requiring 100%
/// byte-exact equality.
#[test]
fn public_encoder_histories_match_original_across_all_features() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    let fixture = |rel: &str| {
        let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel);
        assert!(p.is_file(), "missing tracked fixture: {}", p.display());
        format!("@{}", p.to_str().expect("UTF-8 fixture path"))
    };
    let jpg_prog = fixture("tests/data/jpeg-writer/progressive.jpg");
    let icc_hex: String = std::fs::read(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/data/decode-test/scRGB-v2.icc"),
    )
    .expect("tracked scRGB-v2.icc fixture")
    .iter()
    .map(|b| format!("{b:02x}"))
    .collect();

    // 128x128 RGB patch sheet so FindTextLikePatches triggers Dump* debug images.
    let mut patch_pixels = vec![0u8; 128 * 128 * 3];
    for px in patch_pixels.as_chunks_mut::<3>().0 {
        px[0] = 240;
        px[1] = 242;
        px[2] = 238;
    }
    let glyphs: [[u8; 6]; 4] = [
        [0b111110, 0b100010, 0b100010, 0b111110, 0b100010, 0b100010],
        [0b111100, 0b100010, 0b111100, 0b100010, 0b100010, 0b111100],
        [0b011110, 0b100000, 0b100000, 0b100000, 0b100000, 0b011110],
        [0b111110, 0b100000, 0b111100, 0b100000, 0b100000, 0b111110],
    ];
    for row in 0..8 {
        for col in 0..8 {
            let glyph = &glyphs[(row * 3 + col) % glyphs.len()];
            let y0 = 18 + row * 12;
            let x0 = 18 + col * 12;
            for (dy, &bits_row) in glyph.iter().enumerate() {
                for dx in 0..6 {
                    if (bits_row >> (5 - dx)) & 1 != 0 {
                        let off = ((y0 + dy) * 128 + (x0 + dx)) * 3;
                        patch_pixels[off] = 20;
                        patch_pixels[off + 1] = 28;
                        patch_pixels[off + 2] = 44;
                    }
                }
            }
        }
    }
    let patch_hex: String = patch_pixels.iter().map(|b| format!("{b:02x}")).collect();

    let mut requests = vec![
        // 1. Version, init helpers, color-encoding helpers, quality->distance, reset, errors.
        format!(
            "epub-run 0 0 V I0 I1 I4 T0 T1 q{} q{} q{} e x e",
            bits(100.0),
            bits(90.0),
            bits(50.0)
        ),
        // 2. Lossy VarDCT (default effort 7, effort 3, effort 8, resampling, dots, noise, EPF, Gaborish).
        format!(
            "epub-run 0 0 Bw:37,h:29 G0 s- d0,{} o0,0,7 a0,3,2,0,0,{},4,37,29 Z P64",
            bits(1.0),
            37 * 29 * 3
        ),
        format!(
            "epub-run 0 0 Bw:33,h:31 G0 s- d0,{} o0,0,8 o0,7,1 o0,6,1 o0,9,2 o0,10,1 a0,3,2,0,0,{},4,33,31 Z P64",
            bits(1.5),
            33 * 31 * 3
        ),
        format!(
            "epub-run 0 0 Bw:40,h:32 G0 u2,0 s- d0,{} o0,2,2 a0,3,2,0,0,{},4,40,32 Z P64",
            bits(1.0),
            40 * 32 * 3
        ),
        // 3. Lossy VarDCT with ICC profile, CMS, and alpha + extra channel (depth).
        format!(
            "epub-run 0 0 M Bw:24,h:20,ec:2,ab:8 Q{icc_hex} K1,1,8,0,0,0,0,0,0,0,0 n1,6465707468 \
             s- d0,{} D0,0,{} D0,1,{} a0,4,2,0,0,{},20,24,20 E0,1,2,0,0,{},1,4,24,20 Z P64",
            bits(1.0),
            bits(0.5),
            bits(1.5),
            24 * 20 * 4,
            24 * 20
        ),
        // 4. Lossless Modular (fast lossless effort 1, effort 2, effort 7, responsive, float16, custom bitdepth).
        format!(
            "epub-run 0 0 Bw:32,h:24,orig:1 G0 s- y0,1 o0,0,1 a0,3,2,0,0,{},4,32,24 Z P64",
            32 * 24 * 3
        ),
        format!(
            "epub-run 0 0 Bw:25,h:19,orig:1,bits:12 G0 s- y0,1 o0,0,7 o0,16,1 W0,1,0,0 \
             a0,3,3,0,0,{},4,25,19 Z P64",
            25 * 19 * 3 * 2
        ),
        format!(
            "epub-run 0 0 Bw:16,h:16,orig:1,bits:16,exp:5 g0 s- y0,1 o0,0,2 a0,3,5,0,0,{},4,16,16 Z P64",
            16 * 16 * 3 * 2
        ),
        // 5. Progressive AC, QProgressive AC, Progressive DC (levels 1 & 2), center-first group order.
        format!(
            "epub-run 0 0 Bw:64,h:64 G0 s- d0,{} o0,17,1 o0,19,1 o0,13,1 o0,14,20 o0,15,30 \
             a0,3,2,0,0,{},4,64,64 Z P64",
            bits(1.0),
            64 * 64 * 3
        ),
        format!(
            "epub-run 0 0 Bw:64,h:64 G0 s- d0,{} o0,18,1 o0,19,2 a0,3,2,0,0,{},4,64,64 Z P64",
            bits(1.5),
            64 * 64 * 3
        ),
        // 6. Animation / multi-frame layers, cropped frames, blending, extra-channel blend, frame name, jxli.
        format!(
            "epub-run 0 0 U1 Bw:32,h:32,anim:1,tn:10,td:1,ec:1,ab:8 G0 \
             s- o0,31,1 h0,2,0,0,0,0,0,0,0,0,0,0,0,0,1 N0,6630 a0,4,2,0,0,{},4,32,32 \
             s0 o0,31,0 h1,3,0,0,0,1,4,4,16,16,2,1,0,1,0 t1,0,2,1,0,1 N1,6631 a1,4,2,0,0,{},4,16,16 \
             F Z P64",
            32 * 32 * 4,
            16 * 16 * 4
        ),
        // 7. Output processor + chunked frame input (output modes 0, 1, 2).
        format!(
            "epub-run 0 0 w15,0,0,0 Bw:48,h:40 G0 s- d0,{} o0,40,0 c0,1,3,2,0,0,4,48,40,4,0,2,0 i r",
            bits(1.0)
        ),
        format!(
            "epub-run 0 0 w15,2,0,0 Bw:48,h:40 G0 s- d0,{} o0,40,1 c0,1,3,2,0,0,4,48,40,0,0,2,0 i r",
            bits(1.0)
        ),
        format!(
            "epub-run 0 0 w15,0,0,0 U1 Bw:48,h:40 G0 s- d0,{} o0,40,2 c0,1,3,2,0,0,4,48,40,0,0,2,0 i r",
            bits(1.0)
        ),
        // 8. Container + uncompressed & brob-compressed metadata boxes + CloseBoxes/CloseFrames.
        format!(
            "epub-run 0 0 U1 X Bw:16,h:16 G0 s- d0,{} o0,32,5 \
             O45786966,12,0,0000000049492a0008000000 \
             O786d6c20,48,1 a0,3,2,0,0,{},4,16,16 F Y P64",
            bits(1.0),
            16 * 16 * 3
        ),
        // 9. Lossless JPEG recompression with jbrd reconstruction metadata.
        format!("epub-run 0 0 J1 s- j0,{jpg_prog} Z P64"),
        // 10. Custom JxlMemoryManager (full VarDCT encode via mm=2 + exact alloc/free log & OOM via mm=1).
        format!(
            "epub-run 2 0 Bw:16,h:16 G0 s- d0,{} a0,3,2,0,0,{},4,16,16 Z P64",
            bits(1.0),
            16 * 16 * 3
        ),
        "epub-run 1 0 s- s- X O45786966,4,0 Bw:8,h:8 G0 a0,3,2,0,0,192 x s-".to_string(),
        "epub-run 1 1 V".to_string(),
        "epub-run 1 2 Bw:8,h:8 G0 s-".to_string(),
        // 11. JxlEncoderStatsCreate / CollectStats / StatsGet / StatsMerge / StatsDestroy.
        format!(
            "epub-run 0 0 $c $c Bw:32,h:32 G0 s- d0,{} o0,0,7 $a0,0 a0,3,2,0,0,{},4,32,32 Z P64 \
             $g0 $m1,0 $g1 $g- $d0 $d1 $d-",
            bits(1.0),
            32 * 32 * 3
        ),
        // 12. JxlEncoderSetParallelRunner: null, ThreadParallelRunner, ResizableParallelRunner, FakeRunner.
        format!(
            "epub-run 0 0 @0 Bw:32,h:32 G0 s- d0,{} a0,3,2,0,0,{},4,32,32 Z P64",
            bits(1.0),
            32 * 32 * 3
        ),
        format!(
            "epub-run 0 0 @t2 Bw:64,h:64 G0 s- d0,{} a0,3,2,0,0,{},4,64,64 Z P64",
            bits(1.0),
            64 * 64 * 3
        ),
        format!(
            "epub-run 0 0 @r4 Bw:64,h:64,orig:1 G0 s- y0,1 o0,0,2 a0,3,2,0,0,{},4,64,64 Z P64",
            64 * 64 * 3
        ),
        format!(
            "epub-run 0 0 @f42,4 Bw:64,h:64 G0 s- d0,{} a0,3,2,0,0,{},4,64,64 Z P64",
            bits(1.0),
            64 * 64 * 3
        ),
        // 13. JxlEncoderSetDebugImageCallback (triggers Dump* hooks on patch sheet).
        format!(
            "epub-run 0 0 Bw:128,h:128 G0 s- d0,{} o0,0,7 o0,8,1 !s0,1 \
             a0,3,2,0,0,{},x{patch_hex} Z P64 !r",
            bits(1.0),
            128 * 128 * 3
        ),
        // 14. Codestream level & expert options (effort 11) + float option (photon noise).
        format!(
            "epub-run 0 0 A L10 Bw:16,h:16 G0 l s- d0,{} f0,5,{} o0,0,11 a0,3,2,0,0,{},4,16,16 Z P64",
            bits(1.0),
            bits(200.0),
            16 * 16 * 3
        ),
    ];

    // Also include a multi-group VarDCT streaming history (> 8 groups) via output processor.
    requests.push(format!(
        "epub-run 0 0 w15,0,0,0 Bw:768,h:768 G0 s- d0,{} o0,34,2 c0,1,3,2,0,0,4,768,768,0,0,2,0 i r",
        bits(1.0)
    ));

    let originals = super::original_observations(&requests);
    for (request, cpp) in requests.iter().zip(&originals) {
        let mut args = request.split_whitespace();
        assert_eq!(args.next(), Some("epub-run"));
        let rust = driver::observe(&mut args);
        assert_eq!(&rust.text, cpp, "in-process Rust mismatch: {request}");
    }
    println!(
        "encoder-all-features: {} C++/Rust histories matched exactly",
        requests.len()
    );
}
