use crate::IoSpec;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Case-sensitive identifier of an economic example.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DatasetKey {
    /// Democracy and economic growth.
    Ddcg,
    /// Money demand in Denmark.
    Denmark,
    /// Monthly US macroeconomic indicators.
    FredMd,
    /// Quarterly US macroeconomic indicators.
    FredQd,
    /// Hamilton's real GNP growth sample.
    GnpHamilton,
    /// US corporate investment, ten firms.
    Grunfeld,
    /// Quarterly US policy instruments and external shocks.
    MpShocks,
    /// County teen employment and minimum wages.
    Mpdta,
    /// Married women's labour market participation.
    Mroz,
    /// Nile flows at Aswan.
    Nile,
    /// OECD selection from Penn World Table.
    Pwt,
    /// Industrial process measurements.
    Stackloss,
    /// Illustrative two-sector transactions and satellite accounts.
    Wiot,
}

/// Observation calendar or non-temporal row organization.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DatasetFrequency {
    /// Calendar periods YYYY-MM.
    Monthly,
    /// Calendar periods YYYYQn.
    Quarterly,
    /// Calendar years YYYY.
    Annual,
    /// Unique observation identifiers.
    CrossSection,
    /// Suppliers in transactions-column order.
    InputOutput,
}

/// Description of one numeric column in normalized file order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DatasetVariable {
    /// Exact case-sensitive CSV heading.
    pub label: String,
    /// Measurement unit before any optional stationarity transformation.
    pub unit: String,
    /// Representation in the file. For FRED use the single recommended code 1–7.
    /// Codes are retained for later analysis and never applied on load.
    pub transformation: String,
    /// FRED originating agency identifier. Omit for other sources.
    pub agency: Option<String>,
}

/// Source record and normalized extraction contract for one edition.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DatasetEntry {
    /// Stable dataset name.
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
    /// First calendar month or quarter, one for annual data.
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
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DatasetFile {
    /// Complete unquoted UTF-8 CSV bytes, up to 16 MiB. Each row starts
    /// with key and vintage followed by axis labels and numeric fields.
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

/// Offline catalogue query with optional delivery of one pinned CSV.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DatasetSpec {
    /// Omit to list all thirteen examples in inventory order.
    pub key: Option<DatasetKey>,
    /// Exact release identifier. Requires a key.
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
    /// Declared file licence.
    pub licence: String,
    /// Caller-declared usage rights.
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
    /// Row-major numerical observations. Blank cells remain absent.
    pub values: Vec<Vec<Option<f64>>>,
    /// Checked national accounts for the two-sector example.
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
