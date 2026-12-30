//! Source discovery, verified local acquisition and provider header normalization.
//! The manifest indexes caller-owned bytes by edition, year and name.
//! Header transforms run only when reading or inspecting those bytes.

use super::super::{
    input_output::{accounts, check_row},
    io_reader::digest,
    regional::aggregate_raw,
};
use crate::{FinalUse, IoMetadata, IoSector, IoSpec, RegionalTable, check_work, check_workspace};
use finstack_quant_core::{Error, Result, math::summation::neumaier_sum};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Interpretation of decoded workbook or delimited rows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum IoLayout {
    /// Caller-supplied axes on a numerical rectangular table.
    Generic,
    /// OECD inter-country input-output table with labelled rows and columns.
    OecdIcio {
        /// Release year 2016, 2018, 2021 or 2023.
        release: u16,
        /// Combine Chinese and Mexican subdivisions on both production axes
        /// and the final-use axis. Inspection requires this flag to be false.
        merge_subdivisions: bool,
    },
    /// WIOD 2013 world table with region and industry header rows.
    Wiod2013,
}

/// Source and table system for catalogue lookup and file tracking.
/// Only OECD ICIO and WIOD 2013 have provider-specific reader layouts.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum IoProvider {
    /// OECD inter-country tables in the 2016, 2018, 2021 or 2023 release.
    OecdIcio,
    /// World Input-Output Database, 2013 edition covering 1995–2011.
    Wiod,
    /// EXIOBASE 3.8.2 with product classifications on both transaction axes.
    ExiobasePxp,
    /// EXIOBASE 3.8.2 with industry classifications on both transaction axes.
    ExiobaseIxi,
    /// Global Resource Input Output Assessment, release code "057" including its leading zero.
    Gloria,
}

/// A catalogue vintage and its available annual coverage.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IoRelease {
    /// Source and table system identifying the namespace of the release code.
    pub provider: IoProvider,
    /// Edition code to pass unchanged to the catalogue release filter.
    pub release: String,
    /// First available transaction year, independent of the publication year.
    pub first_year: i32,
    /// Latest covered year, including nowcasts where distributed.
    pub last_year: i32,
    /// Provider page for retrieval, access conditions and source terms.
    pub url: String,
}

/// An externally acquired, unmodified file with independent digest pin.
/// Name, source and licence must be nonempty and contain neither control
/// characters nor surrounding whitespace.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IoFile {
    /// Filename within one provider, edition and year. Directory components are invalid.
    pub name: String,
    /// Original nonempty file bytes, compressed if acquired as an archive.
    pub bytes: Vec<u8>,
    /// Expected SHA-256 of the original bytes, including any archive, in 64 lowercase hex digits.
    pub sha256: String,
    /// Original download URL or offline source identifier.
    pub source: String,
    /// Applicable licence or provider terms identifier.
    pub licence: String,
}

/// Verified identity and provenance of one acquired file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IoManifest {
    /// Source and product system used to distinguish files with the same name.
    pub provider: IoProvider,
    /// Exact provider release code, including leading zeros.
    pub release: String,
    /// Transaction year selected within the release’s coverage.
    pub year: i32,
    /// Safe filename within that vintage and year.
    pub name: String,
    /// Verified SHA-256 digest of the original file.
    pub sha256: String,
    /// Length of the verified file in bytes before any decompression.
    pub size: usize,
    /// Source URL or local provenance label.
    pub source: String,
    /// Licence or terms identifier recorded with the file’s provenance.
    pub licence: String,
}

/// Catalogue query and optional verification of caller-supplied files.
/// The release identifies the publication vintage. The year identifies
/// transactions covered by that release. For example, OECD release "2023"
/// covers reference years 1995 through 2020 inclusive.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IoCatalogueSpec {
    /// Restrict results to one source and table system. Omit to search all sources.
    pub provider: Option<IoProvider>,
    /// Match the exact edition string, such as "057". Omit for all editions.
    pub release: Option<String>,
    /// Keep releases covering this transaction year. Omit for unrestricted coverage.
    pub year: Option<i32>,
    /// New files to verify. Supply all three filters when nonempty.
    pub files: Vec<IoFile>,
    /// Previous manifest, keyed by provider, edition, year and name.
    /// Pass an empty vector for an initial query. Duplicate keys fail.
    pub cache: Vec<IoManifest>,
    /// Allow a verified file to replace an existing entry with changed
    /// content or provenance. Identical entries are reused with either setting.
    pub replace: bool,
}

/// Release choices and updated offline cache index.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IoCatalogueFit {
    /// Vintages matching all supplied filters, in source and release order.
    pub releases: Vec<IoRelease>,
    /// Complete index to pass as the next query’s cache, including untouched releases.
    pub manifest: Vec<IoManifest>,
    /// Names in this request that matched existing entries exactly.
    pub reused: Vec<String>,
}

const OECD: &str = "https://www.oecd.org/en/data/datasets/inter-country-input-output-tables.html";
const EXIO: &str = "https://zenodo.org/records/5589597";
const RELEASES: &[(IoProvider, &str, i32, i32, &str)] = &[
    (IoProvider::OecdIcio, "2016", 1995, 2011, OECD),
    (IoProvider::OecdIcio, "2018", 2005, 2015, OECD),
    (IoProvider::OecdIcio, "2021", 1995, 2018, OECD),
    (IoProvider::OecdIcio, "2023", 1995, 2020, OECD),
    (
        IoProvider::Wiod,
        "2013",
        1995,
        2011,
        "https://www.rug.nl/ggdc/valuechain/wiod/wiod-2013-release?lang=en",
    ),
    (IoProvider::ExiobasePxp, "3.8.2", 1995, 2022, EXIO),
    (IoProvider::ExiobaseIxi, "3.8.2", 1995, 2022, EXIO),
    (
        IoProvider::Gloria,
        "057",
        1990,
        2027,
        "https://ielab.info/resources/gloria/supportingdocs",
    ),
];

pub(super) fn invalid(msg: &str) -> Error {
    Error::Validation(format!("Input-output source: {msg}"))
}

fn supported(provider: IoProvider, release: &str, year: i32) -> bool {
    RELEASES.iter().any(|&(p, v, first, last, _)| {
        provider == p && release == v && (first..=last).contains(&year)
    })
}

fn check_entry(name: &str, sha256: &str, source: &str, licence: &str, size: usize) -> Result<()> {
    if matches!(name, "." | "..")
        || name.contains(['/', '\\', ':'])
        || size == 0
        || size as u64 > 9_007_199_254_740_991
        || [name, source, licence]
            .iter()
            .any(|s| s.is_empty() || s.trim() != *s || s.chars().any(char::is_control))
        || sha256.len() != 64
        || !sha256
            .bytes()
            .all(|v| v.is_ascii_hexdigit() && !v.is_ascii_uppercase())
    {
        return Err(invalid(
            "invalid file name, size, provenance or SHA-256 pin",
        ));
    }
    Ok(())
}

/// Filter input-output releases and verify original files before indexing them.
///
/// The caller owns transport and byte storage. This operation verifies each
/// supplied file, preserves unselected entries and returns the complete new
/// index atomically. Reuse requires identical provenance and digest. Existing
/// entries alone are records of past acquisition and do not reverify storage.
///
/// # Arguments
///
/// * `spec` - [`crate::IoCatalogueSpec`] filters releases by provider, exact
///   edition string and covered transaction year. Leave `files` empty
///   for a query with any subset of the filters. To register files,
///   supply all three filters plus each file’s original bytes, name,
///   lowercase SHA-256 digest, source and licence. Start with an empty
///   cache or pass a previous manifest. Set `replace` only to accept
///   changed content or provenance under an existing cache key.
///
/// # Returns
///
/// An [`IoCatalogueFit`] with matching releases and the complete manifest,
/// including cache entries outside the selection. Pass `manifest` as `cache`
/// on the next request to detect changed files. No data is downloaded,
/// persisted or parsed by this call.
///
/// # References
///
/// Yamano, Alsamawi, Webb, Cimper, Zürcher and Chiapin Pechansky (2023),
/// [Development of the OECD Inter Country Input-Output Database 2023](https://doi.org/10.1787/5a5d0665-en),
/// for the OECD edition. Each release record links to its own provider’s
/// distribution page and terms.
///
/// # Errors
///
/// Rejects unknown vintages, incompatible years, duplicate files, unsafe names,
/// incomplete provenance, digest mismatch and unauthorized replacement.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{io_catalogue, IoCatalogueSpec, IoProvider};
///
/// let selection = io_catalogue(&IoCatalogueSpec {
///     provider: Some(IoProvider::OecdIcio),
///     release: Some("2023".into()),
///     year: Some(2019),
///     files: vec![],
///     cache: vec![],
///     replace: false,
/// })?;
/// assert_eq!(selection.releases.len(), 1);
/// assert!(selection.manifest.is_empty());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn io_catalogue(spec: &IoCatalogueSpec) -> Result<IoCatalogueFit> {
    let releases: Vec<_> = RELEASES
        .iter()
        .copied()
        .filter(|&(provider, release, first_year, last_year, _)| {
            spec.provider.is_none_or(|p| p == provider)
                && spec.release.as_deref().is_none_or(|r| r == release)
                && spec
                    .year
                    .is_none_or(|y| (first_year..=last_year).contains(&y))
        })
        .map(
            |(provider, release, first_year, last_year, url)| IoRelease {
                provider,
                release: release.into(),
                first_year,
                last_year,
                url: url.into(),
            },
        )
        .collect();
    if releases.is_empty() {
        return Err(invalid(
            "no release covers the requested provider, edition and year",
        ));
    }
    let count = spec.cache.len().saturating_add(spec.files.len());
    check_workspace(count.saturating_mul(80))?;
    let work = spec
        .files
        .iter()
        .fold(0usize, |n, f| n.saturating_add(f.bytes.len()));
    check_work(work, "Input-output file verification")?;
    let mut positions = BTreeMap::new();
    for (i, f) in spec.cache.iter().enumerate() {
        check_entry(&f.name, &f.sha256, &f.source, &f.licence, f.size)?;
        if !supported(f.provider, &f.release, f.year)
            || positions
                .insert((f.provider, &f.release, f.year, &f.name), i)
                .is_some()
        {
            return Err(invalid("invalid or duplicate cache entry"));
        }
    }
    let mut manifest = spec.cache.clone();
    let mut reused = vec![];
    let mut names = BTreeSet::new();
    for f in &spec.files {
        let (Some(provider), Some(release), Some(year)) = (spec.provider, &spec.release, spec.year)
        else {
            return Err(invalid(
                "files require provider, edition and reference year",
            ));
        };
        check_entry(&f.name, &f.sha256, &f.source, &f.licence, f.bytes.len())?;
        if !names.insert(&f.name) {
            return Err(invalid("duplicate acquisition name"));
        }
        if digest(&f.bytes) != f.sha256 {
            return Err(invalid("SHA-256 mismatch"));
        }
        let entry = IoManifest {
            provider,
            release: release.clone(),
            year,
            name: f.name.clone(),
            sha256: f.sha256.clone(),
            size: f.bytes.len(),
            source: f.source.clone(),
            licence: f.licence.clone(),
        };
        if let Some(&i) = positions.get(&(provider, release, year, &f.name)) {
            if entry == manifest[i] {
                reused.push(f.name.clone());
            } else if spec.replace {
                manifest[i] = entry;
            } else {
                return Err(invalid("cache conflict requires explicit replacement"));
            }
        } else {
            manifest.push(entry);
        }
    }
    Ok(IoCatalogueFit {
        releases,
        manifest,
        reused,
    })
}

// Preserve source axis positions until all heading and shape checks succeed.
// A supplier row need not have the same position as its buying column.
#[derive(Default)]
pub(super) struct Axes {
    pub(super) sectors: Vec<IoSector>,
    pub(super) uses: Vec<FinalUse>,
    pub(super) sources: Vec<usize>,
    pub(super) buyers: Vec<usize>,
    pub(super) destinations: Vec<usize>,
    pub(super) output: Option<usize>,
    pub(super) output_row: Option<usize>,
    pub(super) primary: Option<usize>,
    pub(super) taxes: Option<usize>,
    pub(super) factors: Vec<usize>,
}

pub(super) fn cell(row: &[String], i: usize) -> &str {
    row.get(i)
        .map_or("", |s| s.trim().trim_start_matches('\u{feff}'))
}

fn number(row: &[String], i: usize) -> Result<f64> {
    cell(row, i)
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| invalid("missing or nonnumeric provider flow"))
}

fn take(row: &[String], indices: &[usize]) -> Result<Vec<f64>> {
    indices.iter().map(|&i| number(row, i)).collect()
}

pub(super) fn one(slot: &mut Option<usize>, index: usize) -> Result<()> {
    if slot.replace(index).is_some() {
        return Err(invalid("ambiguous gross output or primary-input label"));
    }
    Ok(())
}

impl Axes {
    fn collect(
        self,
        rows: &[Vec<String>],
        metadata: IoMetadata,
        mut csv: Option<Delimited<'_>>,
    ) -> Result<(RegionalTable, Option<Vec<f64>>)> {
        let mut record = csv::StringRecord::new();
        let mut load = |i: usize| -> Result<std::borrow::Cow<'_, [String]>> {
            if let Some(source) = csv.as_mut() {
                source
                    .reader
                    .seek(source.positions[i].clone())
                    .map_err(invalid_csv)?;
                if !source
                    .reader
                    .read_record(&mut record)
                    .map_err(invalid_csv)?
                {
                    return Err(invalid("missing provider row"));
                }
                return Ok(std::borrow::Cow::Owned(
                    record.iter().map(str::to_owned).collect(),
                ));
            }
            Ok(std::borrow::Cow::Borrowed(&rows[i]))
        };
        let n = self.sectors.len();
        let m = self.uses.len();
        if n == 0
            || m == 0
            || self.sectors.iter().collect::<BTreeSet<_>>().len() != n
            || self.uses.iter().collect::<BTreeSet<_>>().len() != m
        {
            return Err(invalid("empty or repeated provider labels"));
        }
        check_workspace(
            n.saturating_mul(n.saturating_add(m).saturating_add(24))
                .saturating_mul(3),
        )?;
        let mut transactions = Vec::with_capacity(n);
        let mut demand = Vec::with_capacity(n);
        let mut output = self.output.map(|_| Vec::with_capacity(n));
        for &i in &self.sources {
            let row = load(i)?;
            transactions.push(take(&row, &self.buyers)?);
            demand.push(take(&row, &self.destinations)?);
            if let (Some(col), Some(out)) = (self.output, &mut output) {
                out.push(number(&row, col)?);
            }
        }
        if self.taxes.is_some()
            && ((self.primary.is_none() && self.factors.is_empty())
                || self
                    .primary
                    .is_some_and(|i| cell(&rows[i], 0) == "VA+TAXSUB"))
        {
            return Err(invalid(
                "separate taxes require primary inputs excluding taxes",
            ));
        }
        let value_added = if self.primary.is_none() && self.factors.is_empty() {
            None
        } else {
            let mut indices = self.factors;
            indices.extend(self.primary);
            indices.extend(self.taxes);
            let margins = indices
                .into_iter()
                .map(|i| take(&load(i)?, &self.buyers))
                .collect::<Result<Vec<_>>>()?;
            Some(
                (0..n)
                    .map(|j| neumaier_sum(margins.iter().map(|m| m[j])))
                    .collect::<Result<Vec<_>>>()?,
            )
        };
        let mut table = RegionalTable {
            sectors: self.sectors,
            uses: self.uses,
            transactions,
            demand,
            output,
            value_added,
            metadata,
        };
        let purchase_output = self
            .output_row
            .map(|i| take(&load(i)?, &self.buyers))
            .transpose()?;
        if table.output.is_none() {
            table.output.clone_from(&purchase_output);
        }
        Ok((table, purchase_output))
    }
}

pub(super) fn is_output(s: &str) -> bool {
    matches!(
        s,
        "OUT" | "GO" | "GOUT" | "OUTPUT" | "GROSS OUTPUT" | "GROSS OUTPUT AT BASIC PRICES"
    )
}

pub(super) fn is_primary(s: &str) -> bool {
    matches!(
        s,
        "VA" | "VALU" | "VALU_ADD" | "VALUE ADDED" | "VALUE ADDED AT BASIC PRICES" | "VA+TAXSUB"
    )
}

pub(super) fn total(s: &str) -> bool {
    matches!(
        s,
        "TOT"
            | "TOTAL"
            | "TTL"
            | "INT"
            | "TOTAL INTERMEDIATE USE"
            | "TOTAL FINAL USE"
            | "TOTAL USE"
            | "TOTAL OUTPUT"
            | "TOTAL INTERMEDIATE CONSUMPTION"
            | "TOTAL INTERMEDIATE INPUTS"
            | "TOTAL INTERMEDIATE OUTPUT"
            | "TOTAL FINAL DEMAND"
            | "TOTAL OUTPUT AT BASIC PRICES"
            | "TOTALSUP"
            | "TOTALUSE"
    )
}

pub(super) fn region(s: &str) -> bool {
    s.len() == 3
        && s.bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        && s.as_bytes()[0].is_ascii_uppercase()
}

fn split_label(label: &str) -> Result<(&str, &str)> {
    let Some((country, code)) = label.split_once('_') else {
        return Err(invalid("expected OECD region_code heading"));
    };
    if region(country) && !code.trim().is_empty() {
        Ok((country, code))
    } else if region(code) && !country.trim().is_empty() {
        Ok((code, country))
    } else {
        Err(invalid("invalid OECD region or activity label"))
    }
}

// The oldest release can put the destination last. In particular, three-
// character use codes such as INV must not be mistaken for regions.
fn oecd_use(label: &str) -> Option<(&str, &str)> {
    let (left, right) = label.split_once('_')?;
    let category = |code: &str| {
        matches!(
            code,
            "HFCE"
                | "NPISH"
                | "NPS"
                | "GGFC"
                | "GGCF"
                | "GFCF"
                | "INVNT"
                | "INV"
                | "DIRP"
                | "DIRPA"
                | "DPABR"
                | "FD"
                | "P33"
                | "DISC"
        )
    };
    if region(left) && category(right) {
        Some((left, right))
    } else if category(left) && region(right) {
        Some((right, left))
    } else {
        None
    }
}

pub(super) fn check_width(rows: &[Vec<String>], width: usize) -> Result<()> {
    if rows
        .iter()
        .any(|row| row.iter().skip(width).any(|s| !s.trim().is_empty()))
    {
        return Err(invalid(
            "nonempty provider cell beyond the declared headings",
        ));
    }
    Ok(())
}

fn oecd_axes(rows: &[Vec<String>], edition: &str) -> Result<Axes> {
    let mut axes = Axes::default();
    let header = rows
        .first()
        .ok_or_else(|| invalid("missing OECD headings"))?;
    check_width(&rows[1..], header.len())?;
    let mut suppliers = BTreeMap::new();
    let mut tax_regions = BTreeSet::new();
    for (i, row) in rows.iter().enumerate().skip(1) {
        let label = cell(row, 0);
        if is_primary(label) {
            one(&mut axes.primary, i)?;
            continue;
        }
        if matches!(
            label,
            "TAXSUB" | "TAXSUB_I" | "TLS" | "TAX" | "TAXES" | "TAX_PRODUCTS"
        ) {
            one(&mut axes.taxes, i)?;
            continue;
        }
        if is_output(label) || edition == "2016" && label == "X" {
            one(&mut axes.output_row, i)?;
            continue;
        }
        if total(label)
            || matches!(label, "INTT" | "CF" | "FD" | "TAXSUB_F")
            || row.iter().all(|s| s.trim().is_empty())
        {
            continue;
        }
        let key = split_label(label)?;
        if key.1 == "TAXSUB" {
            if !tax_regions.insert(key.0) {
                return Err(invalid("duplicate regional product taxes"));
            }
            axes.factors.push(i);
            continue;
        }
        if total(key.1) {
            continue;
        }
        if suppliers.insert(key, i).is_some() {
            return Err(invalid("duplicate OECD supplier"));
        }
    }
    if !tax_regions.is_empty()
        && (axes.taxes.is_some()
            || axes
                .primary
                .is_none_or(|i| cell(&rows[i], 0) == "VA+TAXSUB"))
    {
        return Err(invalid(
            "regional product taxes require separate value added and no aggregate tax row",
        ));
    }
    let mut totals = None;
    for j in 1..header.len() {
        let label = cell(header, j);
        if is_output(label) || edition == "2016" && label == "X" {
            one(&mut axes.output, j)?;
            continue;
        }
        if label == "TOTAL" && matches!(edition, "2018" | "2021") {
            one(&mut totals, j)?;
            continue;
        }
        if label == "DISC" && edition == "2016" {
            axes.uses.push(FinalUse {
                region: "Unspecified".into(),
                category: "DISC".into(),
            });
            axes.destinations.push(j);
            continue;
        }
        if total(label) || matches!(label, "INTT" | "FD" | "FDT" | "FD_TOTAL" | "TOTAL_FD") {
            continue;
        }
        if let Some((country, category)) = oecd_use(label) {
            axes.uses.push(FinalUse {
                region: country.into(),
                category: category.into(),
            });
            axes.destinations.push(j);
            continue;
        }
        let (country, code) = split_label(label)?;
        if total(code) {
            continue;
        }
        let i = suppliers.remove(&(country, code)).ok_or_else(|| {
            invalid("OECD purchaser has no unique supplier or valid final-use code")
        })?;
        axes.sectors.push(IoSector {
            region: country.into(),
            industry: code.into(),
        });
        axes.sources.push(i);
        axes.buyers.push(j);
    }
    axes.output = axes.output.or(totals);
    if !suppliers.is_empty() {
        return Err(invalid("OECD production axes disagree"));
    }
    Ok(axes)
}

fn parent(region: &str) -> &str {
    match region {
        "CN1" | "CN2" | "CN3" | "CN4" => "CHN",
        "MX1" | "MX2" | "MX3" => "MEX",
        _ => region,
    }
}

use super::super::io_reader::Delimited;
use super::wiod::wiod_axes;
fn invalid_csv(error: csv::Error) -> Error {
    invalid(&error.to_string())
}

// Validate each producer before coalescing aliases. Some parent destinations
// have no separate production row until the split producers are combined.
fn validate_unmerged(table: &RegionalTable) -> Result<()> {
    let final_demand = table
        .demand
        .iter()
        .map(|row| {
            check_row(row, table.uses.len(), "Final sales", false)?;
            neumaier_sum(row.iter().copied())
        })
        .collect::<Result<_>>()?;
    let spec = IoSpec {
        sectors: (0..table.sectors.len()).map(|i| i.to_string()).collect(),
        transactions: table.transactions.clone(),
        final_demand,
        output: table.output.clone(),
        value_added: table.value_added.clone(),
        ..Default::default()
    };
    accounts(&spec)?;
    Ok(())
}

pub(in crate::macro_econ) fn provider_table(
    rows: &[Vec<String>],
    layout: &IoLayout,
    metadata: IoMetadata,
    csv: Option<Delimited<'_>>,
    inspect: bool,
) -> Result<(RegionalTable, Option<Vec<f64>>)> {
    let n = rows.len();
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    check_work(n.saturating_mul(width), "Provider table")?;
    check_workspace(n.saturating_add(width).saturating_mul(40))?;
    let (provider, edition, merge) = match layout {
        IoLayout::Generic => return Err(invalid("generic layout has caller-supplied labels")),
        IoLayout::OecdIcio {
            release,
            merge_subdivisions,
        } => (
            IoProvider::OecdIcio,
            release.to_string(),
            *merge_subdivisions,
        ),
        IoLayout::Wiod2013 => (IoProvider::Wiod, "2013".to_string(), false),
    };
    if !supported(provider, &edition, metadata.year) {
        return Err(invalid("unsupported edition or reference year"));
    }
    let axes = if provider == IoProvider::Wiod {
        wiod_axes(rows, metadata.year)?
    } else {
        oecd_axes(rows, &edition)?
    };
    let (mut table, mut purchase_output) = axes.collect(rows, metadata, csv)?;
    // Extended ICIO retains a parent key for *unsplit* industries.
    // Reject overlapping activity, not zero-filled placeholders.
    if provider == IoProvider::OecdIcio {
        let active: BTreeSet<_> = table
            .sectors
            .iter()
            .enumerate()
            .filter_map(|(i, s)| {
                (table.transactions[i]
                    .iter()
                    .chain(&table.demand[i])
                    .any(|&x| x != 0.)
                    || table.transactions.iter().any(|row| row[i] != 0.)
                    || table.output.as_ref().is_some_and(|x| x[i] != 0.)
                    || table.value_added.as_ref().is_some_and(|x| x[i] != 0.))
                .then_some((s.region.as_str(), s.industry.as_str()))
            })
            .collect();
        if active.iter().any(|&(country, industry)| {
            country != parent(country) && active.contains(&(parent(country), industry))
        }) {
            return Err(invalid(
                "OECD producer active as both parent and subdivision",
            ));
        }
    }
    if inspect && merge {
        return Err(invalid("inspect original subdivisions before merging"));
    }
    if !inspect
        && let Some(reported) = &purchase_output
        && table.output.as_ref() != Some(reported)
    {
        let original = table.output.replace(reported.clone());
        validate_unmerged(&table)?;
        table.output = original;
    }
    if merge {
        let map: BTreeMap<_, _> = table
            .sectors
            .iter()
            .map(|s| s.region.as_str())
            .chain(table.uses.iter().map(|u| u.region.as_str()))
            .filter(|&r| parent(r) != r)
            .map(|r| (r.to_string(), parent(r).to_string()))
            .collect();
        if !map.is_empty() {
            validate_unmerged(&table)?;
            table = aggregate_raw(&table, Some(&map), None)?.table;
            purchase_output = None;
        }
    }
    // The shared read_io path validates the final regional axes and margins.
    Ok((table, purchase_output))
}
