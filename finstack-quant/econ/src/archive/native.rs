//! Atomic, same-directory replacement on native filesystems.
use super::{
    StudyArchiveFit,
    format::{Directory, invalid},
};
use finstack_quant_core::{Error, Result};
use std::{
    io::Write,
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

fn failure(error: impl std::fmt::Display) -> Error {
    Error::Computation(format!("Study file: {error}"))
}

/// A synchronized temporary file in the destination directory. Dropping it
/// without committing leaves the destination unchanged.
#[must_use]
pub struct PendingStudy {
    temporary: NamedTempFile,
    destination: PathBuf,
}
impl PendingStudy {
    /// Atomically replace the destination with the synchronized file.
    /// Returns an error if the filesystem rejects the rename.
    pub fn commit(self) -> Result<()> {
        self.temporary.persist(self.destination).map_err(failure)?;
        Ok(())
    }
}

impl StudyArchiveFit {
    /// Validate and replay all records before staging an archive. This
    /// leaves the destination file unchanged until commit.
    ///
    /// # Arguments
    ///
    /// * `path` - Native destination file in an existing writable directory.
    ///   The temporary lives in that directory to permit atomic replacement.
    ///
    /// # Errors
    ///
    /// Rejects missing or corrupted bytes, a different manifest, invalid paths
    /// and failures creating, writing or synchronizing the temporary file.
    pub fn stage(&self, path: &Path) -> Result<PendingStudy> {
        let directory = Directory::open(&self.bytes)?;
        if directory.manifest != self.manifest {
            return Err(invalid("archive manifest mismatch"));
        }
        if path.file_name().is_none() {
            return Err(invalid("a file name is required"));
        }
        // The fit can be deserialized independently of the pack operation.
        // Stored-byte checks alone would permit an unreadable replacement.
        directory.read(None)?;
        let destination = std::path::absolute(path).map_err(failure)?;
        let parent = destination
            .parent()
            .ok_or_else(|| invalid("missing parent directory"))?;
        let mut temporary = NamedTempFile::new_in(parent).map_err(failure)?;
        temporary.write_all(&self.bytes).map_err(failure)?;
        temporary.as_file().sync_all().map_err(failure)?;
        Ok(PendingStudy {
            temporary,
            destination,
        })
    }

    /// Atomically save a packed study on a native filesystem.
    ///
    /// # Arguments
    ///
    /// * `path` - Destination file in an existing directory. An existing
    ///   file is replaced only after a successful write and synchronization.
    ///
    /// # Errors
    ///
    /// Returns validation errors for corrupt bytes and computation errors for
    /// filesystem failures. Browser clients instead store the returned bytes.
    pub fn save(&self, path: &Path) -> Result<()> {
        self.stage(path)?.commit()
    }
}
