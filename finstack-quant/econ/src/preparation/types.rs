//! Preparation inputs, aligned results and audit records.
use crate::CalendarFit;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One observation or revision, in the original order of the column arrays.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PreparationRow {
    /// Stable nonblank identifier, unique across all releases.
    pub id: String,
    /// Exact, nonblank group key.
    pub entity: String,
    /// Common period ordinal. Consecutive periods differ by one.
    pub period: i32,
    /// Fiscal period end in days since 1970-01-01.
    pub period_end: i32,
    /// First public release day since 1970-01-01.
    pub available: i32,
    /// Revision within an entity and period, increasing by release day. Defaults to zero.
    #[serde(default)]
    pub revision: u32,
    /// Optional nonblank human-readable observation label.
    pub label: Option<String>,
}

/// Nullable data in original row order. Masks cannot hide invalid floating-point values.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum PreparationValues {
    /// Finite real values.
    Float(Vec<Option<f64>>),
    /// Whole numbers in the cross-host safe integer range, magnitude at most 2^53−1.
    Integer(Vec<Option<i64>>),
    /// Indicators, mapped to one for true and zero for false.
    Boolean(Vec<Option<bool>>),
}

fn levels() -> u8 {
    1
}
fn one_period() -> u32 {
    1
}

/// One typed series and its transformation options.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PreparationColumn {
    /// Numeric or indicator cells with explicit nulls.
    pub values: PreparationValues,
    /// Optional row mask. False also marks a supplied placeholder missing.
    pub present: Option<Vec<bool>>,
    /// Original nonblank measurement unit.
    pub unit: String,
    /// Optional nonblank variable definition.
    pub description: Option<String>,
    /// Optional output column name applied after selection.
    pub rename: Option<String>,
    /// FRED code 1 through 7. Defaults to unchanged levels.
    #[serde(default = "levels")]
    pub code: u8,
    /// Optional nonnegative HP penalty for two-sided decomposition of each regular level spell.
    pub hp_lambda: Option<f64>,
}

/// Missing cells in the selected vintage. Absent periods never become observed rows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum PreparationMissing {
    /// Preserve nulls, including internal missing observations.
    #[default]
    Keep,
    /// Interpolate only between observed values within an entity, in period units.
    Interpolate,
    /// Fill from the same entity's observed series mean, leaving all-null series missing.
    GroupMean,
    /// Iterative centered principal components within each entity, retaining observed values.
    Factors {
        /// Positive number of common factors, below the number of selected variables.
        rank: usize,
    },
}

/// One frequency, one fixed cohort and an explicit point-in-time release window.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PreparationSpec {
    /// Keys in original order. For a cross section use one common period and distinct entities.
    pub rows: Vec<PreparationRow>,
    /// Source names mapped to equally long typed columns. A series uses a single entity.
    pub columns: BTreeMap<String, PreparationColumn>,
    /// Frozen nonempty cohort, including peers with no eligible releases.
    pub peers: Vec<String>,
    /// Last admissible period ordinal.
    pub origin: i32,
    /// Inclusive period-end day cutoff since 1970-01-01.
    pub data_cutoff: i32,
    /// Inclusive release day cutoff since 1970-01-01.
    pub as_of: i32,
    /// Observations per year on a regular ordinal grid.
    pub frequency: u32,
    /// Positive lag and difference distance in periods, default one.
    #[serde(default = "one_period")]
    pub lag: u32,
    /// Positive lead distance in periods, default one.
    #[serde(default = "one_period")]
    pub lead: u32,
    /// Distinct input names in output order. Empty selects every name in lexical order.
    #[serde(default)]
    pub select: Vec<String>,
    /// Within-entity repair before transformations, default keep.
    #[serde(default)]
    pub missing: PreparationMissing,
    /// Drop rows with any null transformed cell in the dense view only, default false.
    #[serde(default)]
    pub common_sample: bool,
}

/// Distribution of finite cells in a single variable or group.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PreparationSummary {
    /// Observed cells.
    pub count: usize,
    /// Absent cells, excluding absent calendar periods.
    pub missing: usize,
    /// Arithmetic mean or null for no observations.
    pub mean: Option<f64>,
    /// Median of available observations.
    pub median: Option<f64>,
    /// Sample standard deviation or null below two observations.
    pub std_dev: Option<f64>,
    /// Smallest observation.
    pub min: Option<f64>,
    /// Largest observation.
    pub max: Option<f64>,
}

/// One peer's selected observations and level summaries.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PreparationGroup {
    /// Membership key in the supplied cohort.
    pub entity: String,
    /// First observed period in the selected vintage.
    pub first: Option<i32>,
    /// Last observed period in the selected vintage.
    pub last: Option<i32>,
    /// Number of released rows.
    pub count: usize,
    /// Number of absent periods inside this peer's observed range.
    pub gaps: u32,
    /// Level summaries after repairs, in output column order.
    pub summaries: Vec<PreparationSummary>,
}

/// Provenance of a filled cell on the original level scale.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PreparationRepair {
    /// Zero-based index of the original release.
    pub source_row: usize,
    /// Zero-based selected column index.
    pub column: usize,
    /// Repair rule, including factor rank if used.
    pub method: PreparationMissing,
    /// Replacement in original units.
    pub value: f64,
    /// First usable day, accounting for the row and all donor releases.
    pub usable: i32,
    /// Last donor period, even for releases published early.
    pub last_period: i32,
    /// Whether the calculation used a later period within the frozen vintage.
    pub uses_future: bool,
}

/// Dated two-sided level components. Shorter-than-three spells remain null.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PreparedComponents {
    /// User-selected HP smoothing penalty.
    pub lambda: f64,
    /// Trend in original level units and selected row order.
    pub trend: Vec<Option<f64>>,
    /// Cycle in original level units and selected row order.
    pub cycle: Vec<Option<f64>>,
    /// Latest donor release day per component estimate.
    pub usable: Vec<Option<i32>>,
}

/// Output metadata and sample losses for one selected column.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PreparedVariable {
    /// Original name.
    pub source: String,
    /// Output name.
    pub name: String,
    /// Original level unit.
    pub unit: String,
    /// Unit of transformed entries.
    pub transformed_unit: String,
    /// Variable definition.
    pub description: Option<String>,
    /// FRED transformation number.
    pub code: u8,
    /// Input positions whose selected levels are missing before repair.
    pub missing: Vec<usize>,
    /// Input positions unavailable after transformation, including anchor rows.
    pub dropped: Vec<usize>,
    /// Distribution of observable transformed entries.
    pub summary: PreparationSummary,
    /// Optional historical decomposition of levels.
    pub components: Option<PreparedComponents>,
}

/// One consecutive non-null transformed spell with enough context to reconstruct levels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RestorationPath {
    /// Output variable name.
    pub name: String,
    /// Original level unit.
    pub unit: String,
    /// Entity for this path.
    pub entity: String,
    /// Stationarity transformation from 1 through 7.
    pub code: u8,
    /// Original levels immediately before the first transformed period, oldest first.
    pub anchors: Vec<f64>,
    /// First period represented by values.
    pub first: i32,
    /// Transformed observations, optionally extended with consecutive forecasts.
    pub values: Vec<f64>,
}

/// Frozen sample with an auditable level view and separate transformed observations.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PreparationFit {
    /// Repaired levels, both row permutations, release audit and exact shifts.
    pub calendar: CalendarFit,
    /// Labels aligned with the selected rows.
    pub labels: Vec<Option<String>>,
    /// Column labels, transformation losses and summary statistics.
    pub variables: Vec<PreparedVariable>,
    /// Per-peer membership and balance diagnostics in cohort order.
    pub groups: Vec<PreparationGroup>,
    /// True when every peer has the same nonempty consecutive period grid.
    pub balanced: bool,
    /// Cell changes in original units.
    pub repairs: Vec<PreparationRepair>,
    /// Whether any repair or historical decomposition can require future periods.
    pub uses_future: bool,
    /// Transformed cells in selected row by variable order, including nulls.
    pub matrix: Vec<Vec<Option<f64>>>,
    /// Earliest release day for each transformed cell, null for absent values.
    pub usable: Vec<Vec<Option<i32>>>,
    /// Selected row indices kept in the requested matrix view.
    pub retained: Vec<usize>,
    /// Row-major matrix for finite-data estimators, absent when retained rows have nulls.
    pub dense: Option<Vec<Vec<f64>>>,
    /// Chronological inversion requests by column, entity and spell.
    pub paths: Vec<RestorationPath>,
}

/// Transformed histories or forecasts with explicit anchors and starting dates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RestorationSpec {
    /// Nonempty list of paths. A variable's dates cannot overlap within an entity.
    pub paths: Vec<RestorationPath>,
}

/// Original-scale observations covering the transformed portion of a path.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RestoredPath {
    /// Output variable name.
    pub name: String,
    /// Original level unit.
    pub unit: String,
    /// Entity for this path.
    pub entity: String,
    /// Consecutive periods in input order.
    pub periods: Vec<i32>,
    /// Inverted levels excluding input anchors.
    pub levels: Vec<f64>,
}

/// Dated inverse transformations in original units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RestorationFit {
    /// Reconstructed paths in request order.
    pub paths: Vec<RestoredPath>,
}
