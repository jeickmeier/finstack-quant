//! Caller-owned normalized CSV. Acquisition is deliberately outside the solver.
//!
//! Check the exact byte digest before parsing the header and enforcing
//! the edition's ordered axes. A valid caller pin and a match to an independent
//! catalogue reference are distinct outcomes.

use super::{
    catalogue::{KEYS, entry},
    types::{DatasetData, DatasetEntry, DatasetFile, DatasetFit, DatasetSpec},
    validation::{axes, codebook, invalid, observation, table, text},
};
use crate::{check_names, check_workspace, macro_econ::io_reader::digest};
use finstack_quant_core::{Error, Result};

const LIMIT: usize = 16 * 1024 * 1024;
const LINE: usize = 64 * 1024;

fn measurement(value: &str, index: usize, column: &str) -> Result<Option<f64>> {
    if value.is_empty() {
        return Ok(None);
    }
    value
        .parse::<f64>()
        .ok()
        .filter(|x| x.is_finite())
        .map(Some)
        .ok_or_else(|| {
            Error::Validation(format!(
                "Expected a finite number at observation {index}, column {column}"
            ))
        })
}

fn load(file: &DatasetFile, entry: &DatasetEntry, name: &str) -> Result<DatasetData> {
    let size = file.bytes.len();
    if size == 0
        || size > LIMIT
        || !text(&file.source)
        || !text(&file.licence)
        || !text(&file.permitted_uses)
    {
        return Err(invalid(
            "file must be 1 byte to 16 MiB with explicit source, licence and permitted uses",
        ));
    }
    let cells = entry.rows * entry.columns;
    // CSV scratch, the typed table, variable metadata, row labels and host copies.
    check_workspace(size + cells * 6 + entry.rows * 24 + entry.columns * 1024 + LINE * 4)?;
    let sha256 = digest(&file.bytes);
    if file.sha256 != sha256 {
        return Err(invalid("SHA-256 pin mismatch"));
    }
    let variables = codebook(entry, file)?;
    let mut header = vec!["key".to_owned(), "vintage".to_owned()];
    header.extend(entry.axes.iter().cloned());
    let offset = header.len();
    header.extend(variables.iter().map(|v| v.label.clone()));
    check_names(&header, false)?;
    let csv = std::str::from_utf8(&file.bytes).map_err(|_| invalid("expected UTF-8 CSV"))?;
    if csv.starts_with('\u{feff}')
        || csv.contains('"')
        || csv.lines().any(|line| {
            line.is_empty()
                || line.len() > LINE
                || line.chars().any(char::is_control)
                || line.bytes().filter(|&b| b == b',').count() + 1 != header.len()
        })
    {
        return Err(invalid(
            "expected unquoted rectangular CSV with LF or CRLF and no empty records",
        ));
    }
    if csv.lines().count() != entry.rows + 1 {
        return Err(invalid("unexpected row count for this release"));
    }
    let mut reader = csv::ReaderBuilder::new()
        .quoting(false)
        .from_reader(file.bytes.as_slice());
    let headings = reader
        .headers()
        .map_err(|_| invalid("invalid column headings"))?;
    if !headings.iter().eq(header.iter().map(String::as_str)) {
        return Err(invalid("unexpected label or column order"));
    }
    let mut keys = Vec::with_capacity(entry.rows);
    let mut values = Vec::with_capacity(entry.rows);
    for (i, record) in reader.records().enumerate() {
        let fields = record.map_err(|_| invalid("malformed record"))?;
        if fields.len() != header.len()
            || fields.get(0) != Some(name)
            || fields.get(1) != Some(entry.vintage.as_str())
        {
            return Err(invalid("mismatched file key, vintage or column count"));
        }
        let axis = fields
            .iter()
            .take(offset)
            .skip(2)
            .map(|s| {
                if !text(s) || s.len() > 128 {
                    return Err(invalid("invalid axis label"));
                }
                Ok(s.to_owned())
            })
            .collect::<Result<Vec<_>>>()?;
        let row = fields
            .iter()
            .skip(offset)
            .zip(variables)
            .map(|(value, v)| measurement(value, i + 1, &v.label))
            .collect::<Result<Vec<_>>>()?;
        observation(entry.key, &row)?;
        keys.push(axis);
        values.push(row);
    }
    if keys.len() != entry.rows {
        return Err(invalid("incomplete sample"));
    }
    axes(entry, &keys)?;
    let accounts = table(entry, &values)?;
    Ok(DatasetData {
        source: file.source.clone(),
        licence: file.licence.clone(),
        permitted_uses: file.permitted_uses.clone(),
        synthetic: file.synthetic,
        reference_match: !file.synthetic && entry.sha256.as_ref() == Some(&sha256),
        sha256,
        size,
        variables: variables.to_vec(),
        axes: keys,
        values,
        accounts,
    })
}

/// Browse thirteen source records or load one normalized, independently pinned CSV.
///
/// CSV rows begin with the lower-case dataset key and its exact vintage.
/// Remaining columns follow the catalogue axes and variable order. Dates use
/// YYYY, YYYYQn or YYYY-MM in contiguous ascending order within each entity.
/// Empty numeric cells preserve permitted missing observations. No adjustment,
/// imputation, licensing decision or network access occurs on load.
///
/// # Arguments
///
/// * `spec` - Use an empty [`crate::DatasetSpec`] to list the catalogue or
///   select one key to inspect its edition, row count and ordered axes.
///   To load data, supply that key, the exact catalogue vintage and a
///   [`crate::DatasetFile`] containing the unquoted UTF-8 CSV, independent
///   SHA-256 pin, provenance, usage declarations and synthetic status.
///   FRED and PWT require one [`crate::DatasetVariable`] per numeric
///   column in header order. Leave the codebook empty for fixed layouts.
///
/// # Returns
///
/// A [`crate::DatasetFit`] listing the requested entries. Metadata queries
/// leave `data` absent. A file request returns axes, nullable values,
/// ordered variable definitions and file provenance. The supplied digest
/// checks the exact bytes. Inspect `reference_match` separately for a match
/// to an independent catalogue pin. A successful load does not verify the
/// declared source, rights or agency.
///
/// # Examples
///
/// Inspect the expected layout before supplying any measurements.
///
/// ```
/// use finstack_quant_econ::{DatasetKey, DatasetSpec, dataset};
/// # fn main() -> finstack_quant_core::Result<()> {
/// let result = dataset(&DatasetSpec { key: Some(DatasetKey::Nile), ..Default::default() })?;
/// assert!(result.data.is_none());
/// assert_eq!(result.catalogue[0].axes, ["period"]);
/// assert_eq!(result.catalogue[0].columns, 1);
/// # Ok(())
/// # }
/// ```
///
/// # References
///
/// For the FRED codebooks see McCracken and Ng (2016),
/// [FRED-MD: A Monthly Database for Macroeconomic Research](https://doi.org/10.1080/07350015.2015.1086655),
/// and McCracken and Ng (2020),
/// [FRED-QD: A Quarterly Database for Macroeconomic Research](https://doi.org/10.3386/w26872).
/// The catalogue describes a restricted selection of series. The transformation
/// codes travel with the data and [`crate::prepare_sample()`] can apply them.
///
/// # Errors
///
/// Rejects incomplete provenance, excessive input, altered bytes, wrong
/// editions, invalid codebooks, missing identifiers, broken calendars,
/// malformed measurements and inconsistent input-output accounts.
pub fn dataset(spec: &DatasetSpec) -> Result<DatasetFit> {
    if spec.key.is_none() && spec.vintage.is_some() || spec.file.is_some() && spec.vintage.is_none()
    {
        return Err(invalid("a vintage requires a key and a file requires both"));
    }
    let mut catalogue = Vec::new();
    let mut data = None;
    for (key, name) in KEYS {
        if spec.key.is_some_and(|k| k != key) {
            continue;
        }
        let item = entry(key);
        if spec.vintage.as_ref().is_some_and(|v| v != &item.vintage) {
            return Err(invalid("wrong dataset vintage"));
        }
        if let Some(file) = &spec.file {
            data = Some(load(file, &item, name)?);
        }
        catalogue.push(item);
    }
    Ok(DatasetFit { catalogue, data })
}
