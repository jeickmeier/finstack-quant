//! Atomic, same-directory replacement on native filesystems.
//!
//! Replay precedes writing the temporary file. The pending handle owns the
//! file until commit, so a caller may still abandon a validated replacement.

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

/// A synchronized temporary file on non-`wasm32` targets. Dropping it
/// without committing leaves the destination unchanged.
#[must_use]
pub struct PendingStudy {
    temporary: NamedTempFile,
    destination: PathBuf,
}
impl PendingStudy {
    /// Atomically replace the destination with the synchronized file.
    /// Consumes the pending file. Available only on non-`wasm32` targets.
    ///
    /// # Returns
    ///
    /// Unit once the staged bytes have replaced the destination.
    ///
    /// # Errors
    ///
    /// Returns `Error::Computation` if the filesystem rejects the rename.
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
    /// * `path` - Name the destination file in an existing writable directory.
    ///   A relative path is resolved against the current working directory
    ///   during staging. The synchronized temporary file lives in that same
    ///   directory. Any existing destination stays unchanged until
    ///   [`crate::PendingStudy::commit`] replaces it.
    ///
    /// # Returns
    ///
    /// A native-only [`PendingStudy`] in the destination directory.
    /// Call [`PendingStudy::commit`] to publish the file or drop the
    /// handle to abandon it. Staging requires the bytes from a pack operation.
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
    /// * `path` - Choose a file name in an existing writable directory. Relative
    ///   paths use the current working directory. An existing file is
    ///   atomically replaced after replay and synchronization succeed.
    ///   The file contains the packed FQS1 bytes regardless of extension.
    ///
    /// # Returns
    ///
    /// Unit after replay, synchronization and atomic replacement succeed.
    /// Available only on non-`wasm32` targets. Use [`Self::stage`] to defer
    /// the replacement decision.
    ///
    /// # Errors
    ///
    /// Returns validation errors for corrupt bytes and computation errors for
    /// filesystem failures. Browser clients instead store the returned bytes.
    pub fn save(&self, path: &Path) -> Result<()> {
        self.stage(path)?.commit()
    }
}
