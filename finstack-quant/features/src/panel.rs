//! JSON and typed-spec orchestration for panel transform pipelines.
//!
//! [`transform_panel_json`] accepts a UTF-8 JSON [`PanelTransformSpec`] and returns
//! a JSON [`PanelTransformResult`] (`{"columns": [...]}`) preserving operation order.
//! [`transform_panel`] is the typed Rust entry point and preserves
//! operation order in [`PanelTransformResult`].

use crate::cross_sectional::ResolvedCrossSectionalOp;
use crate::index::{entity_runs, partition_by, sorted_indices};
use crate::timeseries::ResolvedTimeSeriesOp;
use crate::{CrossSectionalOp, TimeSeriesOp};
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::cell::OnceCell;
use std::collections::BTreeSet;

fn deserialize_non_null_optional_value<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<Value>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    if value.is_null() {
        return Err(serde::de::Error::custom(
            "panel operation 'params' must be a JSON object when provided, not null",
        ));
    }
    Ok(Some(value))
}

/// Apply a list of named panel transforms from a JSON specification.
///
/// Operations run sequentially. Each op reads the previous column by default;
/// set `input` to `"values"` or an earlier operation name to select a source.
///
/// # Arguments
///
/// * `spec_json` - UTF-8 JSON document encoding a [`PanelTransformSpec`],
///   including values, required partition columns, and named operations. Each
///   operation may set optional `input` (`None` default: previous column, or
///   raw `values` for the first op).
///
/// # Errors
///
/// Returns a validation error when the specification is malformed or an
/// operation cannot be evaluated. The core JSON reader rejects duplicate
/// object keys, including repeated controls inside an operation's `params`.
pub fn transform_panel_json(spec_json: &str) -> Result<String> {
    let spec: PanelTransformSpec =
        finstack_quant_core::wire::parse_json(spec_json, "invalid panel transform JSON")?;
    let result = transform_panel(&spec)?;
    serde_json::to_string(&result)
        .map_err(|err| Error::Internal(format!("failed to serialize panel transform: {err}")))
}

/// Apply a list of named panel transforms from a typed specification.
///
/// Operations run sequentially. Each op reads the previous column by default;
/// set `input` to `"values"` or an earlier operation name to select a source.
///
/// # Arguments
///
/// * `spec` - Typed panel-transform specification whose operations reference
///   row-aligned values and the partition columns they require.
///
/// # Errors
///
/// Returns a validation error when the specification is malformed, an
/// operation name is reserved or duplicated, `input` names an unknown or
/// not-yet-evaluated column, or an operation cannot be evaluated. The whole
/// specification is checked before any operation runs, so a mistake in it is
/// reported ahead of a numerical failure in an earlier operation.
pub fn transform_panel(spec: &PanelTransformSpec) -> Result<PanelTransformResult> {
    for (name, keys) in [
        ("entity", &spec.entity),
        ("order", &spec.order),
        ("time_key", &spec.time_key),
    ] {
        if let Some(keys) = keys {
            crate::types::validate_lengths(spec.values.len(), &[(name, keys.len())])?;
        }
    }
    let mut names = BTreeSet::new();
    for operation in &spec.operations {
        check_name("operation", operation.name(), &mut names)?;
    }
    let steps = (0..spec.operations.len())
        .map(|at| PanelStep::resolve(spec, at))
        .collect::<Result<Vec<_>>>()?;

    // Each grouping is built at most once, by the first step that needs it.
    let indices = OnceCell::new();
    let runs = OnceCell::new();
    let partitions = OnceCell::new();
    let mut columns: Vec<PanelTransformColumn> = Vec::with_capacity(steps.len());
    for (step, operation) in steps.into_iter().zip(&spec.operations) {
        let source = step
            .source
            .map_or(spec.values.as_slice(), |at| columns[at].values.as_slice());
        let values = match step.op {
            StepOp::Timeseries { op, entity, order } => {
                let runs = runs.get_or_init(|| {
                    entity_runs(
                        entity,
                        indices.get_or_init(|| sorted_indices(entity, order)),
                    )
                });
                op.apply_runs(source, runs)?
            }
            StepOp::CrossSectional { op, time_key } => op.apply_partitions(
                source,
                partitions.get_or_init(|| partition_by(time_key.iter().map(String::as_str))),
            )?,
        };
        columns.push(PanelTransformColumn {
            name: operation.name().to_string(),
            values,
        });
    }
    PanelTransformResult::new(columns)
}

/// One pipeline operation with its parameters, source and key columns checked.
struct PanelStep<'a> {
    /// Position of the source column; `None` reads the raw `values`.
    source: Option<usize>,
    op: StepOp<'a>,
}

enum StepOp<'a> {
    Timeseries {
        op: ResolvedTimeSeriesOp,
        entity: &'a [String],
        order: &'a [String],
    },
    CrossSectional {
        op: ResolvedCrossSectionalOp,
        time_key: &'a [String],
    },
}

impl<'a> PanelStep<'a> {
    fn resolve(spec: &'a PanelTransformSpec, at: usize) -> Result<Self> {
        let operation = &spec.operations[at];
        let source = match operation.input() {
            None => at.checked_sub(1),
            Some("values") => None,
            Some(requested) => Some(
                spec.operations[..at]
                    .iter()
                    .position(|earlier| earlier.name() == requested)
                    .ok_or_else(|| {
                        Error::Validation(format!(
                            "panel transform operation '{}' input '{requested}' is unknown",
                            operation.name()
                        ))
                    })?,
            ),
        };
        let op = match operation {
            PanelOperation::Timeseries { op, params, .. } => StepOp::Timeseries {
                op: ResolvedTimeSeriesOp::resolve(*op, params.as_ref())?,
                entity: required_keys(&spec.entity, "entity", "time-series")?,
                order: required_keys(&spec.order, "order", "time-series")?,
            },
            PanelOperation::CrossSectional { op, params, .. } => StepOp::CrossSectional {
                op: ResolvedCrossSectionalOp::resolve(*op, params.as_ref())?,
                time_key: required_keys(&spec.time_key, "time_key", "cross-sectional")?,
            },
        };
        Ok(Self { source, op })
    }
}

fn required_keys<'a>(
    keys: &'a Option<Vec<String>>,
    name: &str,
    family: &str,
) -> Result<&'a [String]> {
    keys.as_deref().ok_or_else(|| {
        Error::Validation(format!(
            "panel transform {name} is required for {family} operations"
        ))
    })
}

/// Reject a blank, reserved or repeated name. `what` says what is being named.
pub(crate) fn check_name<'a>(
    what: &str,
    name: &'a str,
    seen: &mut BTreeSet<&'a str>,
) -> Result<()> {
    let problem = if name.trim().is_empty() {
        format!("panel transform {what} name must not be empty")
    } else if name == "values" {
        format!("panel transform {what} name must not be the reserved name 'values'")
    } else if !seen.insert(name) {
        format!("duplicate panel transform {what} name '{name}'")
    } else {
        return Ok(());
    };
    Err(Error::Validation(problem))
}

/// Specification for a panel transform pipeline.
#[derive(Clone, Debug, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PanelTransformSpec {
    /// Input numeric value column. `None` represents missing data.
    pub values: Vec<Option<f64>>,
    /// Entity key for time-series operations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entity: Option<Vec<String>>,
    /// Lexicographic order key for time-series operations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<Vec<String>>,
    /// Partition key for cross-sectional operations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_key: Option<Vec<String>>,
    /// Ordered operations evaluated sequentially; each reads the previous
    /// column unless `input` selects `values` or an earlier named column.
    pub operations: Vec<PanelOperation>,
}

/// A named panel transform operation.
#[derive(Clone, Debug, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(tag = "family", rename_all = "snake_case", deny_unknown_fields)]
pub enum PanelOperation {
    /// Time-series operation evaluated within each entity.
    #[schemars(transform = crate::schema::timeseries_params)]
    Timeseries {
        /// Output column name. Must not be the reserved name `values`.
        name: String,
        /// Operation to evaluate.
        op: TimeSeriesOp,
        /// Numeric parameters for the selected operation. Omit unused keys.
        #[schemars(with = "std::collections::BTreeMap<String, f64>")]
        #[serde(
            default,
            deserialize_with = "deserialize_non_null_optional_value",
            skip_serializing_if = "Option::is_none"
        )]
        params: Option<Value>,
        /// Source column. `None` (default) uses the previous operation output,
        /// or the raw `values` column for the first operation. May name
        /// `values` or an already evaluated column; forward references fail.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        input: Option<String>,
    },
    /// Cross-sectional operation evaluated within each time partition.
    #[schemars(transform = crate::schema::cross_sectional_params)]
    CrossSectional {
        /// Output column name. Must not be the reserved name `values`.
        name: String,
        /// Operation to evaluate.
        op: CrossSectionalOp,
        /// Numeric parameters for the selected operation. Omit unused keys.
        #[schemars(with = "std::collections::BTreeMap<String, f64>")]
        #[serde(
            default,
            deserialize_with = "deserialize_non_null_optional_value",
            skip_serializing_if = "Option::is_none"
        )]
        params: Option<Value>,
        /// Source column. `None` (default) uses the previous operation output,
        /// or the raw `values` column for the first operation. May name
        /// `values` or an already evaluated column; forward references fail.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        input: Option<String>,
    },
}

impl PanelOperation {
    /// Return the output column name.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Timeseries { name, .. } | Self::CrossSectional { name, .. } => name,
        }
    }

    /// Return the requested source column name, if any.
    fn input(&self) -> Option<&str> {
        match self {
            Self::Timeseries { input, .. } | Self::CrossSectional { input, .. } => input.as_deref(),
        }
    }
}

/// A named column aligned to the rows of a panel.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PanelTransformColumn {
    /// Column name.
    pub name: String,
    /// Values aligned to the input `values` column.
    pub values: Vec<Option<f64>>,
}

/// Ordered result columns of a panel transform pipeline or a rolling regression.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(try_from = "PanelTransformResultWire")]
pub struct PanelTransformResult {
    /// Output columns, for a pipeline in the order of its operations.
    columns: Vec<PanelTransformColumn>,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct PanelTransformResultWire {
    columns: Vec<PanelTransformColumn>,
}

impl TryFrom<PanelTransformResultWire> for PanelTransformResult {
    type Error = Error;

    fn try_from(wire: PanelTransformResultWire) -> Result<Self> {
        Self::new(wire.columns)
    }
}

impl PanelTransformResult {
    /// Validate result columns before making them available for lookup or export.
    ///
    /// # Arguments
    ///
    /// * `columns` - Ordered columns with exact, unique, nonblank names other
    ///   than `values`. Every column must have the same number of rows and
    ///   each present cell must be finite. An empty collection is valid.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] on invalid names, lengths or cells.
    pub fn new(mut columns: Vec<PanelTransformColumn>) -> Result<Self> {
        let mut names = BTreeSet::new();
        let expected_len = columns.first().map_or(0, |col| col.values.len());
        for col in &mut columns {
            check_name("result column", &col.name, &mut names)?;
            if col.values.len() != expected_len {
                return Err(Error::Validation(format!(
                    "panel transform result column '{}' length {} does not match {}",
                    col.name,
                    col.values.len(),
                    expected_len
                )));
            }
            crate::types::validate_output(&mut col.values)?;
        }
        Ok(Self { columns })
    }

    /// Borrow all validated columns in operation order.
    #[must_use]
    pub fn get_columns(&self) -> &[PanelTransformColumn] {
        &self.columns
    }

    /// Consume the result and take ownership of the ordered columns.
    #[must_use]
    pub fn into_columns(self) -> Vec<PanelTransformColumn> {
        self.columns
    }

    /// Look up an output column by name.
    ///
    /// # Arguments
    ///
    /// * `name` - Exact operation output name as supplied in the panel
    ///   specification; lookup is case-sensitive and returns `None` when no
    ///   column matches.
    #[must_use]
    pub fn get_column(&self, name: &str) -> Option<&[Option<f64>]> {
        self.columns
            .iter()
            .find(|column| column.name == name)
            .map(|column| column.values.as_slice())
    }

    /// Project the nullable numeric results in operation order.
    ///
    /// Each column retains its input row order and distinguishes absent values
    /// from numeric values. An empty result yields a table without columns.
    ///
    /// # Errors
    ///
    /// Propagates any additional constraints of the table representation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let columns = self
            .columns
            .iter()
            .map(|column| {
                TableColumn::new(
                    &column.name,
                    TableColumnData::NullableFloat64(column.values.clone()),
                )
            })
            .collect();
        TableEnvelope::new(columns, Default::default())
    }
}
