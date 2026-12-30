//! Native HDF5 transport for the Quant study embedded in a Julia exchange.
//!
//! Only the contiguous byte dataset crosses the boundary. Reject external
//! storage, chunking and filters before extracting the embedded study.

use super::format::{Directory, MAX_BYTES, invalid};
use finstack_quant_core::Result;
use hdf5_pure::{ContiguousStorage, Datatype, File, FileBuilder, Layout};

/// A Quant study at `/quant/fqs1` in a Julia JLD2 or ordinary HDF5 file.
///
/// Available only on non-`wasm32` targets. The exchange value is one
/// unfiltered, contiguous vector of unsigned bytes.
/// A Julia host can add its own model alongside this vector. Quant neither
/// reconstructs Julia objects nor establishes that neighboring datasets agree
/// with the Quant records. A host exchanging both must verify their agreement.
///
/// Both directions verify the FQS1 directory, version and stored hashes without
/// expanding members or running any model. Use [`crate::study_archive`] with
/// [`crate::StudyArchiveSpec::Read`] to validate and replay the desired records.
/// The hashes detect corruption and provide no authentication.
pub struct StudyContainer;

impl StudyContainer {
    /// Largest accepted outer file, including any accompanying Julia data.
    pub const MAX_FILE_BYTES: usize = 32 * 1024 * 1024;

    /// Write a fresh HDF5 exchange image readable by JLD2.
    ///
    /// The image contains just the Quant dataset. It has no Julia model header.
    /// Keep an original dual-format file separately to preserve its Julia objects.
    ///
    /// # Arguments
    ///
    /// * `fqs1` - Borrow the complete [`crate::StudyArchiveFit::bytes`] returned
    ///   by packing, up to 16 MiB. The directory and stored hashes must be
    ///   valid for this crate version. The encoder copies the archive into
    ///   the HDF5 dataset without changing its internal compression.
    ///
    /// # Returns
    ///
    /// Owned HDF5 bytes with exactly one dataset, `/quant/fqs1`. The
    /// embedded archive must match this crate's exact version.
    ///
    /// # Errors
    ///
    /// Rejects malformed directories, mismatched stored hashes or HDF5 encoding failures.
    pub fn encode(fqs1: &[u8]) -> Result<Vec<u8>> {
        Directory::open(fqs1)?;
        let mut file = FileBuilder::new();
        let mut group = file.create_group("quant");
        group.create_dataset("fqs1").with_data(fqs1);
        file.add_group(group.finish());
        file.finish().map_err(invalid)
    }

    /// Extract the original Quant archive without reading Julia model state.
    ///
    /// # Arguments
    ///
    /// * `file` - Pass ownership of a complete JLD2 or HDF5 image, at most
    ///   32 MiB including any adjacent Julia data. Bound the input before
    ///   allocating it. The `/quant/fqs1` dataset must be a nonempty,
    ///   contiguous, unfiltered vector of unsigned bytes stored in this
    ///   file and no larger than 16 MiB. Other datasets are ignored.
    ///
    /// # Returns
    ///
    /// Owned FQS1 bytes for [`crate::study_archive()`], with the directory
    /// and stored checksums verified against this crate's version. Individual
    /// records still require replay to validate their expanded contents.
    ///
    /// # Errors
    ///
    /// Rejects a missing dataset, invalid shape or element type, filters,
    /// external or noncontiguous storage, damaged directories and stored hashes.
    pub fn decode(file: Vec<u8>) -> Result<Vec<u8>> {
        if file.len() > Self::MAX_FILE_BYTES {
            return Err(invalid("HDF5 file exceeds 32 MiB"));
        }
        let image = File::from_bytes(file).map_err(invalid)?;
        let dataset = image.dataset("/quant/fqs1").map_err(invalid)?;
        // Check the logical extent and physical layout before requesting any
        // values. In particular, never materialize fill data or decode chunks.
        let shape = dataset.shape().map_err(invalid)?;
        let [length] = shape.as_slice() else {
            return Err(invalid("expected a one-dimensional /quant/fqs1 dataset"));
        };
        if !(1..=MAX_BYTES as u64).contains(length)
            || dataset.datatype().map_err(invalid)? != Datatype::u8()
            || !dataset.filters().map_err(invalid)?.is_empty()
            || !matches!(
                dataset.layout().map_err(invalid)?,
                Layout::Contiguous {
                    storage: ContiguousStorage::Allocated(_),
                    size,
                } if size == *length
            )
        {
            return Err(invalid(
                "expected a contiguous, unfiltered /quant/fqs1 UInt8 vector up to 16 MiB",
            ));
        }
        let bytes = dataset.read::<u8>().map_err(invalid)?;
        Directory::open(&bytes)?;
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{StudyArchiveSpec, StudyEntry, StudyInput, StudyResult, VarSpec, study_archive};

    fn series(compress: bool) -> Result<Vec<u8>> {
        let input = StudyInput::Series {
            spec: VarSpec {
                names: vec!["y".into()],
                lags: 1,
                intercept: false,
                horizon: 2,
            },
            x: vec![1., 1., 0., 0., 1.],
        };
        let fit = study_archive(&StudyArchiveSpec::Pack {
            name: "simple".into(),
            entries: vec![StudyEntry {
                key: "series".into(),
                input,
                functions: vec![],
            }],
            compress,
            timestamp: None,
            sources: vec![],
            dependencies: vec![],
        })?;
        Ok(fit.bytes)
    }

    #[test]
    fn native_exchange_preserves_bytes_and_forecasts() -> Result<()> {
        // The one-lag series in tests/reference/archive.md has slope 1/2.
        for compress in [false, true] {
            let packed = series(compress)?;
            let file = StudyContainer::encode(&packed)?;
            let bytes = StudyContainer::decode(file.clone())?;
            assert_eq!(bytes, packed);
            let replay = study_archive(&StudyArchiveSpec::Read { bytes, keys: None })?;
            let StudyResult::Series(fit) = &replay.records[0].result else {
                return Err(invalid("expected series"));
            };
            assert_eq!(fit.forecasts.len(), 2);
            assert!((fit.forecasts[0] - 0.5).abs() < 1e-12);
            assert!((fit.forecasts[1] - 0.25).abs() < 1e-12);
            assert!(StudyContainer::decode(file[..32].to_vec()).is_err());
            assert!(StudyContainer::decode(packed).is_err());
        }
        Ok(())
    }

    #[test]
    fn bounds_the_outer_image_before_hdf5_parsing() {
        let oversized = vec![0; StudyContainer::MAX_FILE_BYTES + 1];
        let err = StudyContainer::decode(oversized).unwrap_err();
        assert!(err.to_string().contains("HDF5 file exceeds 32 MiB"));
        assert!(StudyContainer::decode(vec![]).is_err());
    }

    #[test]
    fn rejects_mistyped_or_chunked_datasets_before_extraction() -> Result<()> {
        let payload = series(false)?;
        for kind in ["signed", "matrix", "chunked", "missing"] {
            let mut file = FileBuilder::new();
            let mut group = file.create_group("quant");
            let dataset = group.create_dataset(if kind == "missing" { "other" } else { "fqs1" });
            match kind {
                "signed" => {
                    dataset.with_data(&payload.iter().map(|v| *v as i8).collect::<Vec<_>>())
                }
                "matrix" => dataset
                    .with_data(&payload)
                    .with_shape(&[1, payload.len() as u64]),
                "chunked" => dataset.with_data(&payload).with_chunks(&[32]),
                _ => dataset.with_data(&payload),
            };
            file.add_group(group.finish());
            assert!(StudyContainer::decode(file.finish().map_err(invalid)?).is_err());
        }
        Ok(())
    }

    #[test]
    fn rejects_broken_stored_digest_on_both_paths() -> Result<()> {
        let mut packed = series(true)?;
        let last = packed
            .last_mut()
            .ok_or_else(|| invalid("missing archive"))?;
        *last ^= 1;
        assert!(StudyContainer::encode(&packed).is_err());
        let mut file = FileBuilder::new();
        let mut group = file.create_group("quant");
        group.create_dataset("fqs1").with_data(&packed);
        file.add_group(group.finish());
        let err = StudyContainer::decode(file.finish().map_err(invalid)?).unwrap_err();
        assert!(err.to_string().contains("stored digest mismatch"));
        Ok(())
    }
}
