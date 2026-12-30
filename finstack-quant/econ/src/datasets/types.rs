//! Contracts for browsing release metadata and loading an authorized CSV.
//!
//! Keep the catalogue entry with its decoded data. The CSV digest covers
//! the original bytes while variable definitions and source rights remain
//! separate caller declarations.

use crate::IoSpec;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Case-sensitive identifier of an economic example.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DatasetKey {
    /// Annual country panel of democracy indicators and log income per person.
    Ddcg,
    /// Quarterly Danish money demand and interest rate series.
    Denmark,
    /// Monthly FRED-MD indicators with a caller-supplied federal series codebook.
    FredMd,
    /// Quarterly FRED-QD indicators with a caller-supplied federal series codebook.
    FredQd,
    /// Hamilton's quarterly US real GNP growth sample in historical vintages.
    GnpHamilton,
    /// Annual US investment panel with ten firms and three numeric fields.
    Grunfeld,
    /// Quarterly US policy instruments and external shocks.
    MpShocks,
    /// County teen employment and minimum wages.
    Mpdta,
    /// Cross-sectional labour participation and earnings observations for married women.
    Mroz,
    /// Annual Nile flow observations at Aswan, indexed by year.
    Nile,
    /// OECD selection from Penn World Table.
    Pwt,
    /// Cross-sectional nitric-acid plant inputs and stack loss.
    Stackloss,
    /// Illustrative two-sector transactions and satellite accounts.
    Wiot,
}

/// Observation calendar or non-temporal row organization.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DatasetFrequency {
    /// Calendar months formatted as `YYYY-MM`, advancing one month per row.
    Monthly,
    /// Calendar quarters formatted as `YYYYQn`, with quarters numbered 1–4.
    Quarterly,
    /// Calendar years formatted as `YYYY`, consecutive within each entity.
    Annual,
    /// One unique `id` per observation, without a time axis.
    CrossSection,
    /// One row per supplier, ordered to match the transaction columns.
    InputOutput,
}

/// Description of one numeric column in normalized file order.
///
/// # FRED eligibility
///
/// The loader excludes headings beginning with `S&P` and the following
/// labels, compared without regard to ASCII case, regardless of the
/// supplied agency. Check the rights for every remaining series as well.
///
/// `HWI`, `HWIX`, `HWIURATIO`, `HWIURATIOX`, `VIXCLSX`, `UMCSENTX`, `OILPRICEX`,
/// `AAA`, `BAA`, `AAAFFM`, `BAAFFM`, `AAA10YM`, `BAA10YM`, `MORTGAGE30US`,
/// `MORTG10YRX`, `SPCS20RSA`, `SPCS10RSA`, `USEPUINDXM`, `NIKKEI225`, `NASDAQCOM`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DatasetVariable {
    /// Exact case-sensitive CSV heading, distinct from the other headings
    /// and axis keys. Caller labels are nonempty, at most 128 UTF-8 bytes
    /// with no surrounding whitespace, control characters, commas or double quotes.
    pub label: String,
    /// Measurement unit before any optional stationarity transformation.
    pub unit: String,
    /// Representation in the file. For FRED use the single recommended code 1–7.
    /// Codes are retained for later analysis and never applied on load.
    pub transformation: String,
    /// Required for FRED. Use exactly `BEA`, `BLS`, `Census`, `DOL`, `FRB`,
    /// `Treasury` or `FHFA`. Omit for PWT and all other sources.
    /// See [the eligibility exclusions](#fred-eligibility) on this type.
    pub agency: Option<String>,
}

/// Source record and normalized extraction contract for one edition.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DatasetEntry {
    /// Stable key identifying the release family when querying [`crate::dataset()`].
    pub key: DatasetKey,
    /// Release, archive vintage or publication year for a historical extract.
    pub vintage: String,
    /// Original publisher or custodian.
    pub provider: String,
    /// Independent study citation or attribution.
    pub attribution: String,
    /// Provider or codebook page. The loader does not open this URL.
    pub url: String,
    /// Terms or unresolved licence status of the source.
    pub licence: String,
    /// Use conditions for the underlying material.
    pub permitted_uses: String,
    /// Acquisition and normalization instructions.
    pub retrieval: String,
    /// Population and series selection.
    pub selection: String,
    /// Time interval or independent observation layout.
    pub frequency: DatasetFrequency,
    /// First calendar year, absent for non-temporal records.
    pub first_year: Option<u16>,
    /// One-based starting month or quarter, one for annual data, absent
    /// for cross sections and input-output accounts.
    pub first_subperiod: Option<u8>,
    /// Number of entity blocks for panels, one for a single series, absent otherwise.
    pub entities: Option<usize>,
    /// Expected observation count across all entities.
    pub rows: usize,
    /// Numeric fields per row excluding axes and release identifiers.
    pub columns: usize,
    /// Ordered CSV key fields after key and vintage, before measurements.
    pub axes: Vec<String>,
    /// Fixed column descriptions. For FRED and PWT the source-specific
    /// selection and codebook must accompany the pinned file.
    pub variables: Vec<DatasetVariable>,
    /// Whether this release is included with the software.
    pub bundled: bool,
    /// SHA-256 of the independently normalized reference CSV, when available.
    /// This does not imply that the observations are distributed.
    pub sha256: Option<String>,
    /// Limitations on matching the reference sample.
    pub gap: String,
}

/// Caller-owned CSV and independent pin for one normalized release.
///
/// Supply source, licence and permitted-use statements separately from
/// the CSV. Each must contain 1–1024 UTF-8 bytes without surrounding
/// whitespace or control characters. The file digest excludes these
/// statements and the variable codebook.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DatasetFile {
    /// Unquoted UTF-8 CSV, 1 byte to 16 MiB, without a byte order mark.
    /// Records use LF or CRLF, at most 64 KiB per line with no empty lines.
    /// The header begins `key,vintage`, then axis and measurement headings.
    /// Repeat the release key and vintage on each observation row.
    pub bytes: Vec<u8>,
    /// Independently supplied lowercase hexadecimal SHA-256 of those exact bytes.
    pub sha256: String,
    /// Source identifier, including release and extraction details when applicable.
    pub source: String,
    /// Rights or licence statement applicable to the supplied file.
    pub licence: String,
    /// Uses the caller is authorized to make of the file.
    pub permitted_uses: String,
    /// True for invented observations, including demonstration files.
    pub synthetic: bool,
    /// Exact ordered codebook required for FRED and PWT. Omit for fixed layouts.
    #[serde(default)]
    pub variables: Vec<DatasetVariable>,
}

/// Offline catalogue query for [`crate::dataset()`].
///
/// Start with a key to read the release contract. For a file request,
/// copy the returned vintage exactly and follow the entry’s `axes` and
/// `variables` order in the CSV header.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DatasetSpec {
    /// Omit to list all thirteen examples in inventory order.
    pub key: Option<DatasetKey>,
    /// Exact release identifier from [`crate::DatasetEntry::vintage`].
    /// Requires a key even for metadata queries. Omit to inspect the
    /// catalogue edition before supplying a file.
    pub vintage: Option<String>,
    /// Supply only with both key and vintage. Omit to browse metadata.
    pub file: Option<DatasetFile>,
}

/// Validated data and its file-specific provenance.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DatasetData {
    /// Original source declaration supplied by the caller.
    pub source: String,
    /// File licence copied from the caller without independent verification.
    pub licence: String,
    /// Caller-declared usage rights for these exact bytes.
    pub permitted_uses: String,
    /// Distinguishes synthetic demonstrations from user-supplied observations.
    pub synthetic: bool,
    /// Verified SHA-256 of the exact supplied CSV, including line endings.
    pub sha256: String,
    /// True only for non-synthetic files matching an independent catalogue pin.
    pub reference_match: bool,
    /// Number of bytes covered by the digest.
    pub size: usize,
    /// Ordered variable definitions, including caller-supplied selections.
    pub variables: Vec<DatasetVariable>,
    /// One row of ordered axis labels per observation.
    pub axes: Vec<Vec<String>>,
    /// One row per observation, one cell per variable in codebook order.
    /// Permitted blank cells remain absent. No stationarity codes are applied.
    pub values: Vec<Vec<Option<f64>>>,
    /// Validated input-output accounts only for [`DatasetKey::Wiot`].
    pub accounts: Option<IoSpec>,
}

/// Matching catalogue entries and the optional decoded table.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DatasetFit {
    /// All requested records, or just the loaded release.
    pub catalogue: Vec<DatasetEntry>,
    /// Present only after verifying and decoding a supplied file.
    pub data: Option<DatasetData>,
}
