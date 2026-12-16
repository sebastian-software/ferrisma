use std::borrow::Cow;
use std::fs::{self, DirBuilder, File, Permissions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};

pub(crate) struct StagedReplacement {
    _staging: StagingDirectory,
    staged_path: PathBuf,
    destination: PathBuf,
}

impl StagedReplacement {
    pub(crate) fn stage(
        destination: &Path,
        write: impl FnOnce(&mut File) -> io::Result<()>,
    ) -> io::Result<Self> {
        let (destination, permissions) = resolve(destination)?;
        let parent = destination
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        // Resolve the parent to an absolute path so staging cleanup and final
        // publication remain immune to working-directory changes (issue #513).
        let parent = fs::canonicalize(parent)?;
        let file_name = destination.file_name().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "destination has no file name")
        })?;
        let destination = parent.join(file_name);

        let staging = StagingDirectory::create(&parent)?;
        let staged_path = staging.0.join("output");
        let mut staged_file = File::create_new(&staged_path)?;
        write(&mut staged_file)?;
        if let Some(permissions) = permissions {
            // Carry over the ordinary read, write, and execute bits.
            #[cfg(unix)]
            let permissions = Permissions::from_mode(permissions.mode() & 0o777);
            staged_file.set_permissions(permissions)?;
        }
        staged_file.sync_all()?;
        drop(staged_file);
        Ok(Self {
            _staging: staging,
            staged_path,
            destination,
        })
    }

    pub(crate) fn publish(self) -> io::Result<()> {
        fs::rename(&self.staged_path, &self.destination)
    }
}

pub(crate) fn replace(
    destination: &Path,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    StagedReplacement::stage(destination, write)?.publish()
}

fn resolve(destination: &Path) -> io::Result<(Cow<'_, Path>, Option<Permissions>)> {
    match fs::symlink_metadata(destination) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok((Cow::Borrowed(destination), None));
        }
        Err(error) => return Err(error),
        Ok(_) => {}
    }

    // Keep an existing link and stage beside its target, which may be on
    // another filesystem. Canonicalization rejects a dangling link.
    let resolved = fs::canonicalize(destination)?;
    if !fs::symlink_metadata(&resolved)?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "destination is not a regular file",
        ));
    }
    // Check the same write access as a direct write without truncating the
    // file. A rename alone would only check the directory's permissions.
    let original = File::options().write(true).open(&resolved)?;
    Ok((
        Cow::Owned(resolved),
        Some(original.metadata()?.permissions()),
    ))
}

// Keep staged bytes private on Unix while giving a newly created file the
// usual umask-derived mode. Staging under the parent keeps the rename on its
// filesystem. Creating the directory exclusively avoids colliding with other
// invocations or reusing a stale directory after a process exit.
struct StagingDirectory(PathBuf);

impl StagingDirectory {
    fn create(parent: &Path) -> io::Result<Self> {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let builder = DirBuilder::new();
        #[cfg(unix)]
        let builder = {
            let mut builder = builder;
            builder.mode(0o700);
            builder
        };
        let pid = std::process::id();
        for _ in 0..128 {
            let sequence = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = parent.join(format!(".ferrisma-output-{pid}-{sequence}"));
            match builder.create(&path) {
                Ok(()) => {
                    let staging = Self(path);
                    // Even a umask that masks owner bits must allow staging.
                    #[cfg(unix)]
                    {
                        let permissions = fs::metadata(&staging.0)?.permissions();
                        let mode = permissions.mode();
                        if mode & 0o700 != 0o700 {
                            fs::set_permissions(
                                &staging.0,
                                fs::Permissions::from_mode(mode | 0o700),
                            )?;
                        }
                    }
                    return Ok(staging);
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "cannot reserve a staging directory",
        ))
    }
}

impl Drop for StagingDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.0.join("output"));
        let _ = fs::remove_dir(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::{self, Write};

    use super::{StagingDirectory, replace};

    #[test]
    fn a_partial_write_preserves_the_destination_and_cleans_up() {
        let directory = StagingDirectory::create(&std::env::temp_dir()).unwrap();
        let destination = directory.0.join("output");
        fs::write(&destination, b"previous image").unwrap();

        let error = replace(&destination, |file| {
            file.write_all(b"partial image")?;
            assert_eq!(fs::read(&destination)?, b"previous image");
            Err(io::Error::other("simulated write failure"))
        })
        .unwrap_err();

        assert_eq!(error.to_string(), "simulated write failure");
        assert_eq!(fs::read(&destination).unwrap(), b"previous image");
        assert_eq!(fs::read_dir(&directory.0).unwrap().count(), 1);
    }

    #[test]
    fn a_failed_rename_keeps_the_destination_and_cleans_up() {
        let directory = StagingDirectory::create(&std::env::temp_dir()).unwrap();
        let destination = directory.0.join("output");

        assert!(
            replace(&destination, |file| {
                file.write_all(b"complete image")?;
                // Simulate a directory appearing after the destination check.
                fs::create_dir(&destination)
            })
            .is_err()
        );

        assert!(destination.is_dir());
        assert_eq!(fs::read_dir(&directory.0).unwrap().count(), 1);
        fs::remove_dir(&destination).unwrap();
    }
}
