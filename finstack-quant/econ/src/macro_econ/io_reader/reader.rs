//! Bounded provider and generic input-output decoding from caller-owned bytes.
use super::super::providers::{IoLayout, provider_table};
use super::{archive, workbook};
use crate::{FinalUse, IoMetadata, IoSector, IoSpec, RegionalTable};
use finstack_quant_core::{Error, Result, math::summation::neumaier_sum};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{fmt::Display, io::Cursor};

pub(super) const INPUT_LIMIT: usize = 128 * 1024 * 1024;
pub(super) const CELL_LIMIT: usize = 6_000_000;
pub(super) const COLUMN_LIMIT: usize = 65_536;
pub(super) const ROW_LIMIT: usize = 200_000;

pub(super) fn invalid(message: impl Display) -> Error {
    Error::Validation(format!("Input-output file: {message}"))
}

pub(crate) fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The selected document format after optional archive extraction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum IoFormat {
    /// UTF-8 comma-delimited text, with doubled quotes inside quoted fields.
    Csv,
    /// UTF-8 tab-delimited text.
    Tsv,
    /// UTF-8 text separated by runs of whitespace.
    Text,
    /// Office Open XML workbook.
    Xlsx,
    /// Legacy Excel compound document, BIFF8.
    Xls,
}

/// Explicit worksheet choice within a workbook.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(
    tag = "kind",
    content = "value",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum IoSheet {
    /// Exact case-sensitive sheet name.
    Name(String),
    /// Zero-based sheet position in workbook order.
    Index(usize),
}

/// File bytes and their independent accounting labels and provenance.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IoReadSpec {
    /// Raw bytes of the entire file or outer ZIP, up to 128 MiB.
    pub bytes: Vec<u8>,
    /// Optional expected SHA-256 of those bytes, 64 hexadecimal digits.
    pub sha256: Option<String>,
    /// Selected file format, including inside a ZIP.
    pub format: IoFormat,
    /// Exact safe ZIP path. Omit for a unique text member or unique matching year.
    pub member: Option<String>,
    /// Required for multiple worksheets and invalid for text.
    pub sheet: Option<IoSheet>,
    /// Replace nonnumeric generic worksheet cells with zero and report them. Default false.
    #[serde(default)]
    pub zero_non_numeric: bool,
    /// Generic numeric rectangle or provider-specific labelled layout.
    pub layout: IoLayout,
    /// Generic row keys in the same order as the first n columns. Omit for providers.
    #[serde(default)]
    pub sectors: Vec<IoSector>,
    /// Generic final-use keys in the remaining column order. Omit for providers.
    #[serde(default)]
    pub uses: Vec<FinalUse>,
    /// Source, year, units, valuation and aggregate labels.
    pub metadata: IoMetadata,
}

/// A nonnumeric worksheet observation deliberately set to zero.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IoReplacement {
    /// One-based row from the top of the sheet.
    pub row: usize,
    /// One-based column from the left edge of the sheet.
    pub column: usize,
    /// Decoded value before the substitution. Empty for a missing cell.
    pub original: String,
}

/// Verified source selection and both representations of the balanced table.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IoReadFit {
    /// Regional production and destination uses with complete accounts.
    pub table: RegionalTable,
    /// Final uses summed over destinations with all producers retained.
    pub national: IoSpec,
    /// SHA-256 of the complete original bytes, in lowercase hexadecimal.
    pub sha256: String,
    /// Selected outer ZIP member, if any.
    pub member: Option<String>,
    /// Selected worksheet name, if any.
    pub sheet: Option<String>,
    /// Applied provider transformation and subdivision settings.
    pub layout: IoLayout,
    /// Substitutions in row-major order.
    pub replacements: Vec<IoReplacement>,
    /// Output less intermediate purchases and primary inputs by sector in table units.
    pub purchase_rounding: Vec<f64>,
    /// Output less intermediate and final sales by sector in table units.
    pub sales_rounding: Vec<f64>,
}

/// Original accounts and independent margin diagnostics before balancing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IoInspection {
    /// Regional production and destination uses with complete accounts.
    pub table: RegionalTable,
    /// Gross outputs in purchaser order when the source reports a bottom row.
    pub purchase_output: Option<Vec<f64>>,
    /// SHA-256 of the complete original bytes, in lowercase hexadecimal.
    pub sha256: String,
    /// Selected outer ZIP member, if any.
    pub member: Option<String>,
    /// Selected worksheet name, if any.
    pub sheet: Option<String>,
    /// Applied provider transformation and subdivision settings.
    pub layout: IoLayout,
    /// Substitutions in row-major order.
    pub replacements: Vec<IoReplacement>,
    /// Output less intermediate purchases and primary inputs by sector in table units.
    pub purchase_rounding: Vec<f64>,
    /// Output less intermediate and final sales by sector in table units.
    pub sales_rounding: Vec<f64>,
}

/// Indexed annual OECD text. Only the header and supplier keys are retained
/// as strings. Numeric records are decoded one at a time in purchaser order.
pub(in crate::macro_econ) struct Delimited<'a> {
    pub(in crate::macro_econ) reader: csv::Reader<std::io::Cursor<&'a [u8]>>,
    pub(in crate::macro_econ) positions: Vec<csv::Position>,
}

#[derive(Default)]
pub(super) struct Grid {
    pub(super) rows: Vec<Vec<String>>,
    pub(super) sheet: Option<String>,
    pub(super) offsets: (usize, usize),
}

fn text_grid(
    bytes: &[u8],
    format: IoFormat,
    indexed: bool,
) -> Result<(Grid, Option<Delimited<'_>>)> {
    let mut source = None;
    let text = std::str::from_utf8(bytes).map_err(invalid)?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut grid = Grid::default();
    let mut cells = 0usize;
    let mut add = |row: Vec<String>| -> Result<()> {
        cells = cells.saturating_add(row.len());
        if grid.rows.len() >= ROW_LIMIT || row.len() > COLUMN_LIMIT || cells > CELL_LIMIT {
            return Err(invalid("text grid exceeds cell limits"));
        }
        grid.rows.push(row);
        Ok(())
    };
    let separator = if format == IoFormat::Tsv { b'\t' } else { b',' };
    // Bound CSV record allocation independently of the decoded grid.
    for line in text.lines() {
        if line.len() > 4 * 1024 * 1024 || line.contains('\0') {
            return Err(invalid("invalid or excessive text record"));
        }
        if format == IoFormat::Text {
            let row: Vec<_> = line
                .split_whitespace()
                .take(COLUMN_LIMIT + 1)
                .map(str::to_owned)
                .collect();
            if !row.is_empty() {
                add(row)?;
            }
        } else {
            let mut quoted = false;
            let mut field_start = true;
            let mut ended = false;
            let mut fields = 1;
            let mut iter = line.bytes().peekable();
            while let Some(b) = iter.next() {
                if quoted {
                    if b == b'"' {
                        if iter.peek() == Some(&b'"') {
                            iter.next();
                        } else {
                            quoted = false;
                            ended = true;
                        }
                    }
                } else if b == separator {
                    fields += 1;
                    field_start = true;
                    ended = false;
                } else if b == b'"' && field_start {
                    quoted = true;
                    field_start = false;
                } else if ended || b == b'"' {
                    return Err(invalid("malformed text quoting"));
                } else {
                    field_start = false;
                }
            }
            if quoted || fields > COLUMN_LIMIT {
                return Err(invalid("unsupported multiline or oversized record"));
            }
        }
    }
    if format != IoFormat::Text {
        let mut csv = csv::ReaderBuilder::new()
            .delimiter(separator)
            .has_headers(false)
            .flexible(true)
            .from_reader(Cursor::new(text.as_bytes()));
        if indexed {
            let mut positions = Vec::new();
            let mut record = csv::StringRecord::new();
            let mut width = 0;
            let mut count = 0usize;
            while csv.read_record(&mut record).map_err(invalid)? {
                count = count.saturating_add(record.len());
                if count > 18_000_000 || record.len() > COLUMN_LIMIT {
                    return Err(invalid("annual provider grid exceeds cell limits"));
                }
                positions.push(
                    record
                        .position()
                        .ok_or_else(|| invalid("missing CSV position"))?
                        .clone(),
                );
                if positions.len() == 1 {
                    width = record.len();
                    add(record.iter().map(str::to_owned).collect())?;
                } else {
                    if record.iter().skip(width).any(|v| !v.trim().is_empty()) {
                        return Err(invalid(
                            "nonempty provider cell beyond the declared headings",
                        ));
                    }
                    let label = record.get(0).unwrap_or_default();
                    if label.len() > 1024
                        || label.trim().is_empty() && record.iter().any(|s| !s.trim().is_empty())
                    {
                        return Err(invalid("invalid provider row label"));
                    }
                    add(vec![label.to_owned()])?;
                }
            }
            source = Some(Delimited {
                reader: csv,
                positions,
            });
        } else {
            for record in csv.records() {
                add(record.map_err(invalid)?.iter().map(str::to_owned).collect())?;
            }
        }
    }
    if grid.rows.is_empty() {
        return Err(invalid("empty document"));
    }
    Ok((grid, source))
}

fn generic(
    grid: &Grid,
    spec: &IoReadSpec,
    replacements: &mut Vec<IoReplacement>,
) -> Result<RegionalTable> {
    let n = spec.sectors.len();
    let width = n.saturating_add(spec.uses.len());
    if n == 0
        || spec.uses.is_empty()
        || grid.rows.len() != n
        || grid.rows.iter().any(|row| row.len() != width)
    {
        return Err(invalid(
            "generic [Z Y] dimensions must match sector and final-use labels",
        ));
    }
    let mut transactions = Vec::with_capacity(n);
    let mut demand = Vec::with_capacity(n);
    for (r, row) in grid.rows.iter().enumerate() {
        let mut numbers = Vec::with_capacity(width);
        for (c, field) in row.iter().enumerate() {
            let i = r + grid.offsets.0 + 1;
            let j = c + grid.offsets.1 + 1;
            let value = match field.trim().parse::<f64>() {
                Ok(x) if x.is_finite() => x,
                Err(_) if spec.zero_non_numeric => {
                    if replacements.len() >= 100_000 {
                        return Err(invalid("excessive zero substitutions"));
                    }
                    replacements.push(IoReplacement {
                        row: i,
                        column: j,
                        original: field.clone(),
                    });
                    0.
                }
                _ => {
                    return Err(invalid(format!(
                        "missing or invalid number at row {i}, column {j}"
                    )));
                }
            };
            numbers.push(value);
        }
        demand.push(numbers.split_off(n));
        transactions.push(numbers);
    }
    Ok(RegionalTable {
        sectors: spec.sectors.clone(),
        uses: spec.uses.clone(),
        transactions,
        demand,
        output: None,
        value_added: None,
        metadata: spec.metadata.clone(),
    })
}

/// Decode a verified text file, workbook or ZIP into labelled input-output accounts.
///
/// # Arguments
///
/// * `spec` - Complete source bytes, optional file digest, member and sheet
///   selectors, provider layout, accounting labels and provenance. Supply a
///   headerless supplier-by-purchaser matrix followed by final-use columns
///   for a generic file. All amounts use the monetary units in metadata.
///
/// # Errors
///
/// Rejects ambiguous selection, hash mismatch, excessive expansion, malformed
/// documents, invalid labels, inconsistent dimensions and contradictory margins.
pub fn read_io(spec: &IoReadSpec) -> Result<IoReadFit> {
    let (raw, national) = decode(spec, false)?;
    Ok(IoReadFit {
        table: raw.table,
        national,
        sha256: raw.sha256,
        member: raw.member,
        sheet: raw.sheet,
        layout: raw.layout,
        replacements: raw.replacements,
        purchase_rounding: raw.purchase_rounding,
        sales_rounding: raw.sales_rounding,
    })
}

/// Inspect signed flows and both reported margins without balancing the source.
///
/// # Arguments
///
/// * `spec` - Same bytes, source pin, selection, units and axes as [`read_io`].
///   Keep original subdivisions so that offsetting discrepancies remain visible.
///   Missing output is derived from sales and missing primary inputs from
///   purchaser output less intermediate purchases, including negative differences.
///
/// # Errors
///
/// Rejects invalid provenance, file selection, size, digest, labels or numbers.
/// Signed values and discrepancies are retained for review or repair. The
/// resulting table must meet the solver's balance requirements before use.
pub fn inspect_io(spec: &IoReadSpec) -> Result<IoInspection> {
    Ok(decode(spec, true)?.0)
}

fn decode(spec: &IoReadSpec, inspect: bool) -> Result<(IoInspection, IoSpec)> {
    if spec.bytes.is_empty() || spec.bytes.len() > INPUT_LIMIT {
        return Err(invalid("empty or oversized input"));
    }
    let sha256 = digest(&spec.bytes);
    if spec
        .sha256
        .as_ref()
        .is_some_and(|s| !s.eq_ignore_ascii_case(&sha256))
    {
        return Err(invalid("SHA-256 mismatch"));
    }
    let book = matches!(spec.format, IoFormat::Xlsx | IoFormat::Xls);
    if !book && (spec.sheet.is_some() || spec.zero_non_numeric) {
        return Err(invalid("worksheet options require a workbook"));
    }
    if !matches!(spec.layout, IoLayout::Generic)
        && (!spec.sectors.is_empty() || !spec.uses.is_empty() || spec.zero_non_numeric)
    {
        return Err(invalid(
            "provider layouts supply labels and require strict numeric cells",
        ));
    }
    let mut budget = archive::EXPANSION;
    let packed = spec.member.is_some()
        || (spec.format != IoFormat::Xlsx && spec.bytes.starts_with(b"PK\x03\x04"));
    let selection = if packed {
        Some(archive::extract(&spec.bytes, Some(spec), &mut budget)?)
    } else {
        None
    };
    let bytes = selection
        .as_ref()
        .map_or(spec.bytes.as_slice(), |(_, b)| b.as_slice());
    let (grid, source) = match spec.format {
        IoFormat::Xlsx => {
            archive::extract(bytes, None, &mut budget)?;
            (
                workbook::xlsx(Cursor::new(bytes), spec.sheet.as_ref())?,
                None,
            )
        }
        IoFormat::Xls => (workbook::xls(bytes, spec.sheet.as_ref())?, None),
        other => text_grid(
            bytes,
            other,
            matches!(spec.layout, IoLayout::OecdIcio { .. }),
        )?,
    };
    let mut replacements = Vec::new();
    let (mut table, purchase_output) = if matches!(spec.layout, IoLayout::Generic) {
        (generic(&grid, spec, &mut replacements)?, None)
    } else {
        provider_table(
            &grid.rows,
            &spec.layout,
            spec.metadata.clone(),
            source,
            inspect,
        )?
    };
    drop(grid.rows);
    let national = if inspect {
        let mut inputs = table.sector_inputs(true)?;
        if inputs.output.is_none() {
            inputs.output = Some(
                table
                    .transactions
                    .iter()
                    .zip(&inputs.final_demand)
                    .map(|(row, y)| neumaier_sum(row.iter().copied().chain([*y])))
                    .collect::<Result<_>>()?,
            );
        }
        if inputs.value_added.is_none() {
            let totals = purchase_output
                .as_ref()
                .or(inputs.output.as_ref())
                .ok_or_else(|| invalid("missing output"))?;
            inputs.value_added = Some(
                totals
                    .iter()
                    .enumerate()
                    .map(|(j, x)| {
                        neumaier_sum(
                            std::iter::once(*x).chain(table.transactions.iter().map(|row| -row[j])),
                        )
                    })
                    .collect::<Result<_>>()?,
            );
        }
        inputs
    } else {
        table.national()?
    };
    table.output.clone_from(&national.output);
    table.value_added.clone_from(&national.value_added);
    let output = table
        .output
        .as_ref()
        .ok_or_else(|| invalid("output unavailable"))?;
    let added = table
        .value_added
        .as_ref()
        .ok_or_else(|| invalid("primary inputs unavailable"))?;
    let sales_rounding = output
        .iter()
        .enumerate()
        .map(|(i, gross)| {
            neumaier_sum(
                std::iter::once(*gross).chain(
                    table.transactions[i]
                        .iter()
                        .chain(&table.demand[i])
                        .map(|v| -v),
                ),
            )
        })
        .collect::<Result<_>>()?;
    let purchase_rounding = purchase_output
        .as_ref()
        .filter(|_| inspect)
        .unwrap_or(output)
        .iter()
        .zip(added)
        .enumerate()
        .map(|(j, (x, v))| {
            neumaier_sum(
                [*x, -v]
                    .into_iter()
                    .chain(table.transactions.iter().map(|row| -row[j])),
            )
        })
        .collect::<Result<_>>()?;
    Ok((
        IoInspection {
            table,
            purchase_output,
            sha256,
            member: selection.map(|(path, _)| path),
            sheet: grid.sheet,
            layout: spec.layout.clone(),
            replacements,
            purchase_rounding,
            sales_rounding,
        },
        national,
    ))
}
