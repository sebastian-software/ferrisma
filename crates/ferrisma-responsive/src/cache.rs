//! A private, disposable cache for encoded output only. Validation and crop planning
//! still happen on each request. The caller owns the directory and its lifetime.
use crate::{Crop, Format, MAX_VARIANT, Result, Variant, WebpSettings};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

// Bump when rendering policy or encoder behavior changes between releases.
// The root manifest ties entries to the engine and its selected codec versions.
const POLICY: &[u8] = b"responsive-v1/codec-defaults-v1/auto-orient-sdr/drop-metadata";
const LIMIT: usize = MAX_VARIANT.div_ceil(3) * 4 + 64 * 1024;

pub(super) struct Cache {
    directory: PathBuf,
    prefix: Sha256,
}

impl Cache {
    pub fn new(root: &Path, source: &[u8], crop: Crop) -> Result<Self> {
        if !root.is_absolute() {
            return Err("FERRISMA_CACHE_DIR must be an absolute private directory".into());
        }
        let directory = root.join("responsive-v1");
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&directory)?;
        if !fs::symlink_metadata(&directory)?.is_dir() {
            return Err("expected a regular responsive cache directory".into());
        }
        let mut prefix = Sha256::new();
        prefix.update(POLICY);
        prefix.update(env!("CARGO_PKG_VERSION"));
        prefix.update(Sha256::digest(include_bytes!("../../../Cargo.toml")));
        prefix.update(Sha256::digest(include_bytes!("../../../Cargo.lock")));
        prefix.update([u8::from(cfg!(feature = "avif"))]);
        prefix.update(Sha256::digest(source));
        prefix.update(serde_json::to_vec(&crop)?);
        Ok(Self { directory, prefix })
    }

    pub fn variant(
        &self,
        width: u32,
        height: u32,
        format: Format,
        webp: WebpSettings,
        render: impl FnOnce() -> Result<Variant>,
    ) -> Result<Variant> {
        let mut hash = self.prefix.clone();
        hash.update(serde_json::to_vec(&(width, height, format))?);
        // Preserve the v1 key for the original WebP defaults and for other
        // formats. Only a WebP variant with different controls needs a suffix.
        if format == Format::Webp && webp != WebpSettings::default() {
            hash.update(b"/webp-lossy/");
            hash.update([webp.method, webp.quality]);
        }
        let key = hash.finalize();
        let file = self.directory.join(format!("{key:x}.bin"));
        if let Some(mut found) = read(&file, &key)?
            && (found.width, found.height, found.format) == (width, height, format)
        {
            found.cached = true;
            return Ok(found);
        }
        let variant = render()?;
        let body = serde_json::to_vec(&variant)?;
        if body.len() > LIMIT {
            return Err("responsive cache record exceeds its budget".into());
        }
        // Publish only complete entries. Concurrent encoders may each finish
        // their work. Readers can use either complete result for this key.
        let mut staged = tempfile::NamedTempFile::new_in(&self.directory)?;
        staged.write_all(&checksum(&key, &body))?;
        staged.write_all(&body)?;
        staged.flush()?;
        staged.persist(&file)?;
        Ok(variant)
    }
}

// Bind the payload to its destination as well as its bytes. This detects a
// misplaced entry or disk corruption. The directory must have trusted writers.
fn checksum(key: &[u8], body: &[u8]) -> [u8; 32] {
    Sha256::new()
        .chain_update(key)
        .chain_update(body)
        .finalize()
        .into()
}

fn read(file: &Path, key: &[u8]) -> Result<Option<Variant>> {
    match fs::symlink_metadata(file) {
        Ok(meta) if !meta.is_file() => return Err("expected a regular cache file".into()),
        Ok(meta) if meta.len() > (LIMIT + 32) as u64 => return Ok(None),
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    }
    let mut record = Vec::new();
    File::open(file)?
        .take((LIMIT + 33) as u64)
        .read_to_end(&mut record)?;
    let Some((tag, body)) = record.split_at_checked(32) else {
        return Ok(None);
    };
    if body.len() > LIMIT || tag != checksum(key, body) {
        return Ok(None);
    }
    Ok(serde_json::from_slice(body).ok())
}
