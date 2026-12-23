use ferrisma::pipeline::{Engine, InputProfilePolicy, OutputFormat, Threads};
use ferrisma::recipe::{Crop, Focus, Quality, Recipe, Source};
use std::error::Error;
use std::fs;

fn main() -> Result<(), Box<dyn Error>> {
    let engine = Engine::new(Threads::Automatic)?;
    let dir = "../public/recipe";
    let photo = format!("{dir}/alpine.jpg");
    let mut records = Vec::new();
    for widths in [&[480, 960, 1440][..], &[480, 960][..]] {
        let recipe = Recipe::new()
            .variant(Crop::aspect(16, 9))
            .widths(widths.iter().copied())
            .formats([OutputFormat::WebP, OutputFormat::Avif])
            .quality(Quality::High)
            .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);
        let outputs = engine.run(Source::path(&photo), &recipe)?;
        assert_eq!(outputs.report.decoder_requests, 1);
        assert_eq!(outputs.targets.len(), widths.len() * 2);
        let mut files = Vec::new();
        for target in outputs.targets {
            let width = target.width;
            assert_eq!(target.height * 16, width * 9);
            let format = match target.format {
                OutputFormat::WebP => "webp",
                OutputFormat::Avif => "avif",
                _ => unreachable!(),
            };
            let name = format!("{width}.{format}");
            let path = format!("{dir}/{name}");
            if widths.len() == 3 {
                fs::write(&path, &target.bytes)?;
            } else {
                assert_eq!(fs::read(path)?, target.bytes);
            }
            files.push(format!(
                r#"{{"width":{width},"format":"{format}","bytes":{}}}"#,
                target.bytes.len()
            ));
        }
        records.push(format!(
            r#"{{"requests":{},"resizes":{},"reuses":{},"sourceBufferBytes":{},"peakManagedBytes":{},"files":[{}]}}"#,
            outputs.report.decoder_requests,
            outputs.report.resize_executions,
            outputs.report.shared_intermediate_reuses,
            outputs.report.source_buffer_bytes,
            outputs.report.peak_managed_bytes,
            files.join(",")
        ));
    }
    fs::write(
        "../app/recipe-runs.json",
        format!("[{}]\n", records.join(",")),
    )?;

    for (name, focus) in [
        ("center", Focus::Center),
        ("hiker", Focus::Point { x: 0.84, y: 0.28 }),
    ] {
        let recipe = Recipe::new()
            .variant(Crop::aspect(1, 1).focus(focus))
            .widths([800])
            .formats([OutputFormat::WebP])
            .quality(Quality::High)
            .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);
        let output = engine.run(Source::path(&photo), &recipe)?;
        fs::write(format!("{dir}/{name}.webp"), &output.targets[0].bytes)?;
    }
    Ok(())
}
