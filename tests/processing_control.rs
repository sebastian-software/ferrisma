//! Public cancellation, deadline, and encoder output limit behavior.
#![cfg(feature = "jpeg-read")]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use ferrisma::pipeline::{
    BatchItem, CancellationToken, EncodeError, EncodeErrorKind, EncodeRequest, EncodedImage,
    EncoderBackend, Engine, ImageFormat, InputProfilePolicy, OutputFormat, OutputGeometry,
    OutputSettings, ProcessingErrorKind, RowEncoder, Threads, TransformOptions, WorkingPrecision,
    transcode, transcode_with,
};

const JPEG: &[u8] = include_bytes!("fixtures/sample.jpg");

fn options() -> TransformOptions {
    TransformOptions::new(OutputGeometry::Exact {
        width: 8,
        height: 8,
    })
    .with_output(OutputSettings::default_for(OutputFormat::WebP))
    .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing)
    .with_transform_threads(Threads::ONE)
}

enum Action<'a> {
    Collect,
    CancelWhileWriting(&'a CancellationToken),
    CancelWhileFinishing(&'a CancellationToken),
    EnforceLimit,
}

struct Backend<'a> {
    action: Action<'a>,
    begins: AtomicUsize,
    rows: AtomicUsize,
    finishes: AtomicUsize,
}

impl<'a> Backend<'a> {
    fn new(action: Action<'a>) -> Self {
        Self {
            action,
            begins: AtomicUsize::new(0),
            rows: AtomicUsize::new(0),
            finishes: AtomicUsize::new(0),
        }
    }

    fn work(&self) -> (usize, usize, usize) {
        (
            self.begins.load(Ordering::Relaxed),
            self.rows.load(Ordering::Relaxed),
            self.finishes.load(Ordering::Relaxed),
        )
    }
}

struct Sink<'a> {
    backend: &'a Backend<'a>,
    limit: usize,
}

impl EncoderBackend for Backend<'_> {
    fn format(&self) -> OutputFormat {
        OutputFormat::WebP
    }

    fn name(&self) -> &'static str {
        "test-control-backend"
    }

    fn begin(&self, request: &EncodeRequest) -> Result<Box<dyn RowEncoder + '_>, EncodeError> {
        self.begins.fetch_add(1, Ordering::Relaxed);
        Ok(Box::new(Sink {
            backend: self,
            limit: request.max_output_bytes,
        }))
    }
}

impl RowEncoder for Sink<'_> {
    fn write_row(&mut self, y: u32, _: &[u8]) -> Result<(), EncodeError> {
        self.backend.rows.fetch_add(1, Ordering::Relaxed);
        match self.backend.action {
            Action::CancelWhileWriting(token) => token.cancel(),
            // This test backend emits one byte per row.
            Action::EnforceLimit if y as usize >= self.limit => {
                return Err(EncodeError::new(
                    EncodeErrorKind::OutputLimitExceeded,
                    "test backend exceeded the encoded output limit",
                ));
            }
            _ => {}
        }
        Ok(())
    }

    fn finish(self: Box<Self>) -> Result<EncodedImage, EncodeError> {
        self.backend.finishes.fetch_add(1, Ordering::Relaxed);
        if let Action::CancelWhileFinishing(token) = self.backend.action {
            token.cancel();
        }
        Ok(EncodedImage::new(OutputFormat::WebP, vec![0; 8], 0, false))
    }
}

#[test]
fn observes_prior_cancellation_and_expiry_before_opening_input() {
    let token = CancellationToken::new();
    let cancelled = options().with_cancellation_token(Some(token.clone()));
    assert!(!cancelled.cancellation_token().unwrap().is_cancelled());
    token.cancel();
    assert!(cancelled.cancellation_token().unwrap().is_cancelled());

    let deadline = Instant::now();
    let expired = options().with_deadline(Some(deadline));
    assert_eq!(expired.deadline(), Some(deadline));
    for (options, message) in [
        (cancelled, "processing was cancelled by the caller"),
        (expired, "processing deadline expired"),
    ] {
        // Opening these bytes would report malformed input.
        let error = transcode(b"", ImageFormat::Jpeg, &options).unwrap_err();
        assert_eq!(error.kind(), ProcessingErrorKind::Cancelled);
        assert_eq!(error.to_string(), message);
    }
}

#[test]
fn cancellation_stops_row_delivery_and_prevents_returning_a_late_result() {
    for precision in [WorkingPrecision::F32, WorkingPrecision::F64Reference] {
        for (during_finish, expected_work) in [(false, (1, 1, 0)), (true, (1, 8, 1))] {
            let token = CancellationToken::new();
            let action = if during_finish {
                Action::CancelWhileFinishing(&token)
            } else {
                Action::CancelWhileWriting(&token)
            };
            let backend = Backend::new(action);
            let options = options()
                .with_precision(precision)
                .with_cancellation_token(Some(token.clone()));
            let error = transcode_with(JPEG, ImageFormat::Jpeg, &options, &backend).unwrap_err();
            assert_eq!(error.kind(), ProcessingErrorKind::Cancelled);
            assert_eq!(backend.work(), expected_work);
        }
    }
}

#[test]
fn batch_cancellation_is_per_item_unless_the_signal_is_shared() {
    let token = CancellationToken::new();
    let cancelled = options().with_cancellation_token(Some(token.clone()));
    token.cancel();
    let backend = Backend::new(Action::Collect);
    let items = [
        BatchItem::new(JPEG, ImageFormat::Jpeg, cancelled.clone()),
        BatchItem::new(
            JPEG,
            ImageFormat::Jpeg,
            cancelled.clone().with_cancellation_token(None),
        ),
        BatchItem::new(JPEG, ImageFormat::Jpeg, cancelled),
    ];
    let results = Engine::new(Threads::ONE)
        .unwrap()
        .transcode_batch_with(&items, &backend);
    assert_eq!(
        results[0].as_ref().unwrap_err().kind(),
        ProcessingErrorKind::Cancelled
    );
    assert_eq!(results[1].as_ref().unwrap().bytes.len(), 8);
    assert_eq!(
        results[2].as_ref().unwrap_err().kind(),
        ProcessingErrorKind::Cancelled
    );
    assert_eq!(backend.work(), (1, 8, 1));
}

#[test]
fn forwards_the_encoded_limit_and_checks_the_final_result() {
    let options = options().with_max_output_bytes(1);
    for (action, expected_work) in [
        (Action::EnforceLimit, (1, 2, 0)),
        (Action::Collect, (1, 8, 1)),
    ] {
        let backend = Backend::new(action);
        let error = transcode_with(JPEG, ImageFormat::Jpeg, &options, &backend).unwrap_err();
        assert_eq!(error.kind(), ProcessingErrorKind::OutputLimitExceeded);
        assert_eq!(backend.work(), expected_work);
    }
}

#[cfg(feature = "webp-write")]
#[test]
fn an_armed_signal_preserves_the_output_and_decoder_work() {
    let jpeg = include_bytes!("fixtures/orientation/jpeg-6.jpg");
    let options = options();
    let baseline = transcode(jpeg, ImageFormat::Jpeg, &options).unwrap();
    let armed = options
        .with_cancellation_token(Some(CancellationToken::new()))
        .with_deadline(Some(Instant::now() + std::time::Duration::from_secs(60)));
    let output = transcode(jpeg, ImageFormat::Jpeg, &armed).unwrap();
    assert_eq!(output.bytes, baseline.bytes);
    assert_eq!(output.report.decoder_work, baseline.report.decoder_work);
}
