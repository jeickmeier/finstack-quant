//! Preparation inputs, aligned results and audit records.
//!
//! Input vectors use release order. After selection, `source_rows` maps
//! calendar positions back to input indices. Dense estimation rows add a
//! second mapping through `retained`. Dates use days since 1970-01-01.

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
    /// Nonblank peer identifier shared by all releases of this entity.
    pub entity: String,
    /// Common period ordinal. Consecutive periods differ by one.
    pub period: i32,
    /// Fiscal period end in days since 1970-01-01.
    pub period_end: i32,
    /// First public release day since 1970-01-01.
    pub available: i32,
    /// Revision within an entity and period, default zero. All revisions
    /// share one period end and have distinct publication days. Revision
    /// numbers must strictly increase with those days.
    #[serde(default)]
    pub revision: u32,
    /// Optional nonblank display label carried into the chosen vintage.
    pub label: Option<String>,
}

/// Nullable data in original row order. Masks cannot hide invalid floating-point values.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum PreparationValues {
    /// Finite measurements in the declared units, with explicit nulls.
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
    /// Optional flag per input row. False masks a placeholder. Without a mask,
    /// only explicit nulls are missing. A true flag on a null is invalid.
    pub present: Option<Vec<bool>>,
    /// Original nonblank measurement unit.
    pub unit: String,
    /// Optional nonblank variable definition.
    pub description: Option<String>,
    /// Output name after selection, defaulting to the source name. It must
    /// be distinct and avoid row keys listed by [`crate::prepared_table()`].
    pub rename: Option<String>,
    /// FRED code for [`crate::transform()`]. Default 1 keeps levels. Codes 2–3
    /// difference levels once or twice, 4 takes logs, 5–6 difference logs
    /// once or twice, and 7 differences decimal growth. Codes 4–7 require
    /// strictly positive levels and gaps restart the transformation.
    #[serde(default = "levels")]
    pub code: u8,
    /// Optional finite, nonnegative HP penalty. A two-sided decomposition
    /// runs on each uninterrupted level spell of at least three observations.
    /// It produces separate components and leaves the transformed matrix intact.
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
        /// Positive common factor count below the selected column count.
        /// Within each entity needing a repair, each variable must have
        /// more observed values than `rank` and each date at least `rank`
        /// observed variables.
        rank: usize,
    },
}

/// One frequency, one fixed cohort and an explicit point-in-time release window.
///
/// Construct a separate request for each decision date. Revisions replace
/// every cell, including nulls. [`crate::prepare_sample()`] shows how the
/// release window affects interpolation and the dense estimation view.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PreparationSpec {
    /// Nonempty release list in source order, which may be unsorted. For a
    /// cross section use one common period and distinct entities.
    pub rows: Vec<PreparationRow>,
    /// At least one source column, with one cell per release in `rows` order.
    /// Names must be nonblank and unique after trimming. Every column is
    /// validated, including columns omitted by `select`.
    pub columns: BTreeMap<String, PreparationColumn>,
    /// Nonempty list of distinct entity names in group-summary order.
    /// Releases outside the cohort are excluded. Peers with no eligible
    /// releases remain in the summaries with a zero count.
    pub peers: Vec<String>,
    /// Last admissible period ordinal on the common grid, independent of release day.
    pub origin: i32,
    /// Inclusive period-end day cutoff since 1970-01-01.
    pub data_cutoff: i32,
    /// Inclusive release day cutoff since 1970-01-01.
    pub as_of: i32,
    /// Positive periods per year on the supplied grid, such as 12 for monthly.
    /// The calendar preserves gaps and does not resample releases.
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
    /// Count of non-null cells used for these statistics.
    pub count: usize,
    /// Absent cells, excluding absent calendar periods.
    pub missing: usize,
    /// Arithmetic mean or null for no observations.
    pub mean: Option<f64>,
    /// Median in series units, absent when all cells are missing.
    pub median: Option<f64>,
    /// Sample standard deviation or null below two observations.
    pub std_dev: Option<f64>,
    /// Smallest observed value, absent for an empty sample.
    pub min: Option<f64>,
    /// Largest observed value, absent for an empty sample.
    pub max: Option<f64>,
}

/// One peer's selected observations and level summaries.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PreparationGroup {
    /// Membership key in the supplied cohort.
    pub entity: String,
    /// First period ordinal, absent for a peer with no eligible release.
    pub first: Option<i32>,
    /// Last period ordinal, absent for a peer with no eligible release.
    pub last: Option<i32>,
    /// Number of selected rows, including rows with null values.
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
    /// Zero-based column in the output variable order after selection.
    pub column: usize,
    /// Repair rule, including factor rank if used.
    pub method: PreparationMissing,
    /// Repaired level in the original unit before transformation.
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
    /// Exact key selected from the input column map.
    pub source: String,
    /// Name after renaming, used for table and column lookup.
    pub name: String,
    /// Measurement unit of the source levels before transformation.
    pub unit: String,
    /// Unit for matrix cells, such as log points for log differences.
    pub transformed_unit: String,
    /// Description copied from the input, absent if none was supplied.
    pub description: Option<String>,
    /// FRED code 1–7 used to generate this matrix column.
    pub code: u8,
    /// Zero-based source row indices whose selected levels are missing before repair.
    pub missing: Vec<usize>,
    /// Zero-based source indices unavailable after transformation, including anchor rows.
    pub dropped: Vec<usize>,
    /// Summary of non-null transformed values before common-sample deletion.
    pub summary: PreparationSummary,
    /// Two-sided decomposition when an HP penalty was requested. Its own
    /// usable dates account for the entire spell.
    pub components: Option<PreparedComponents>,
}

/// One consecutive non-null transformed spell with enough context to reconstruct levels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RestorationPath {
    /// Output column label identifying the variable across spells.
    pub name: String,
    /// Measurement unit of the source levels before transformation.
    pub unit: String,
    /// Peer identifier shared by every observation on this path.
    pub entity: String,
    /// Stationarity transformation from 1 through 7.
    pub code: u8,
    /// Original levels immediately before the first transformed period,
    /// oldest first. Supply no anchors for codes 1 and 4, one for 2 and 5,
    /// or two for 3, 6 and 7. Codes 5–7 require positive anchors.
    pub anchors: Vec<f64>,
    /// Period ordinal of the first value, immediately after any anchors.
    pub first: i32,
    /// Nonempty finite sequence starting at `first`, one transformed value
    /// per consecutive period. Append forecasts in the same units. Code 7
    /// uses changes in decimal growth, with no percentage scaling.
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
    /// Filled cells with their donor timing, empty when no repair was made.
    pub repairs: Vec<PreparationRepair>,
    /// True if a repair used a later period or any HP decomposition was
    /// requested. All inputs are still subject to the vintage cutoff.
    pub uses_future: bool,
    /// Transformed cells in selected row by variable order, including nulls.
    pub matrix: Vec<Vec<Option<f64>>>,
    /// Earliest usable day since 1970-01-01 for each cell of `matrix`,
    /// including required anchors and repair donors. Null for missing values.
    pub usable: Vec<Vec<Option<i32>>>,
    /// Zero-based calendar indices in dense row order. Includes all rows
    /// unless common-sample deletion was requested.
    pub retained: Vec<usize>,
    /// Row-major matrix for finite-data estimators, absent when retained rows have nulls.
    pub dense: Option<Vec<Vec<f64>>>,
    /// Chronological inversion requests by column, entity and spell.
    pub paths: Vec<RestorationPath>,
}

/// Transformed histories or forecasts for [`crate::restore_sample()`].
///
/// Each spell carries its own anchors so that inversion never uses a
/// previous entity's history or fills a gap between paths.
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
    /// Output column label identifying the variable across spells.
    pub name: String,
    /// Measurement unit of the source levels before transformation.
    pub unit: String,
    /// Peer identifier shared by every observation on this path.
    pub entity: String,
    /// Consecutive period ordinals starting at the path's first transformed date.
    pub periods: Vec<i32>,
    /// One level per period in original units, excluding input anchors.
    pub levels: Vec<f64>,
}

/// Dated inverse transformations in original units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RestorationFit {
    /// One reconstructed path per requested spell, preserving request order.
    pub paths: Vec<RestoredPath>,
}
