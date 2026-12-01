//! Typed wrapper for return-contribution attribution results plus the
//! spec extractor shared with the entry point.

use crate::bindings::core::table::{PyArrowTable, PyLabeledSeries};
use crate::bindings::date_utils::extract_date_iso;
use crate::bindings::extract::parse_label;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::tabular_methods;
use crate::bindings::module_utils::{py_to_json_value, py_to_serde};
use crate::errors::{core_to_py, serde_json_to_py, type_error, value_error};
use finstack_quant_attribution::{ReturnContributionPosition, ReturnContributionSpec};
use pyo3::prelude::*;
use pyo3::types::{PyAny, PyDict};
use std::collections::BTreeMap;

/// Read an optional float cell from a DataFrame record, treating ``None``
/// and ``NaN`` as absent.
fn optional_float(record: &Bound<'_, PyDict>, key: &str) -> PyResult<Option<f64>> {
    let Some(value) = record.get_item(key)? else {
        return Ok(None);
    };
    if crate::bindings::dataframe_utils::is_missing_cell(&value)? {
        return Ok(None);
    }
    crate::bindings::dataframe_utils::extract_real_f64(&value, key)
        .map(Some)
        .map_err(|error| value_error(format!("return contribution column {key:?}: {error}")))
}

/// Build one position row from a DataFrame record entry.
fn position_from_record(record: &Bound<'_, PyDict>) -> PyResult<ReturnContributionPosition> {
    let id = record
        .get_item("id")?
        .ok_or_else(|| value_error("return contribution rows need an 'id' column or index"))?;
    let id: String = id.str()?.extract()?;
    let period_return = optional_float(record, "return")?
        .ok_or_else(|| value_error(format!("position {id:?} has no 'return' value")))?;
    let mut groups = BTreeMap::new();
    for (key, value) in record.iter() {
        let key: String = key.extract()?;
        if let Some(dimension) = key.strip_prefix("group:") {
            if crate::bindings::dataframe_utils::is_missing_cell(&value)? {
                continue;
            }
            groups.insert(dimension.to_owned(), value.str()?.extract()?);
        }
    }
    Ok(ReturnContributionPosition {
        id,
        market_value: optional_float(record, "market_value")?,
        weight: optional_float(record, "weight")?,
        period_return,
        groups,
        benchmark_weight: optional_float(record, "benchmark_weight")?,
        benchmark_return: optional_float(record, "benchmark_return")?,
    })
}

/// Read typed position rows from a pandas `DataFrame`, Polars `DataFrame`, or Arrow table.
fn positions_from_dataframe(
    py: Python<'_>,
    frame: &Bound<'_, PyAny>,
) -> PyResult<Vec<ReturnContributionPosition>> {
    use crate::bindings::dataframe_utils::{
        is_pandas_dataframe, table_column_names, table_to_py_records,
    };
    let frame =
        if is_pandas_dataframe(frame)? && !table_column_names(frame)?.iter().any(|c| c == "id") {
            let kwargs = PyDict::new(py);
            kwargs.set_item("names", "id")?;
            frame
                .call_method("rename_axis", (), Some(&kwargs))?
                .call_method0("reset_index")?
        } else {
            frame.clone()
        };
    let records: Vec<Bound<'_, PyDict>> = table_to_py_records(py, &frame)?
        .ok_or_else(|| type_error("expected a DataFrame or Arrow table of positions"))?
        .extract()?;
    records.iter().map(position_from_record).collect()
}

/// Extract a [`ReturnContributionSpec`] from a dict, pandas or Polars
/// DataFrame, or Arrow table.
///
/// DataFrame rows stay typed so non-finite values reach Rust validation.
/// Dict inputs merge keywords before deserialization; duplicate fields
/// raise ``ValueError`` rather than silently overriding either value.
pub(crate) fn extract_return_contribution_spec(
    py: Python<'_>,
    spec: &Bound<'_, PyAny>,
    as_of: Option<&Bound<'_, PyAny>>,
    weighting: Option<&str>,
    factors: Option<&Bound<'_, PyAny>>,
) -> PyResult<ReturnContributionSpec> {
    let normalize_factors =
        |value: &Bound<'_, PyAny>| match crate::bindings::dataframe_utils::table_to_py_records(
            py, value,
        )? {
            Some(records) => py_to_json_value(py, &records, "factors"),
            None => py_to_json_value(py, value, "factors"),
        };
    let mut fields: serde_json::Map<String, serde_json::Value> = match spec.cast::<PyDict>() {
        Ok(dict) => {
            let dict = dict.copy()?;
            if let Some(value) = dict.get_item("as_of")?
                && !value.is_instance_of::<pyo3::types::PyString>()
            {
                dict.set_item("as_of", extract_date_iso(&value)?)?;
            }
            py_to_serde(py, dict.as_any(), "spec")?
        }
        _ => {
            if crate::bindings::dataframe_utils::is_dataframe_like(spec)? {
                let as_of = as_of.ok_or_else(|| {
                    value_error("as_of is required when spec is a DataFrame or Arrow table")
                })?;
                return Ok(ReturnContributionSpec {
                    as_of: extract_date_iso(as_of)?,
                    positions: positions_from_dataframe(py, spec)?,
                    weighting: weighting
                        .map(|label| parse_label(label, "weighting"))
                        .transpose()?
                        .unwrap_or_default(),
                    factors: factors
                        .map(|value| {
                            serde_json::from_value(normalize_factors(value)?).map_err(|e| {
                                serde_json_to_py(e, "invalid return contribution spec")
                            })
                        })
                        .transpose()?
                        .unwrap_or_default(),
                });
            } else {
                return Err(type_error(
                    "spec must be a dict, or a pandas DataFrame, Polars DataFrame, or Arrow table of positions",
                ));
            }
        }
    };
    let factors_json = factors.map(normalize_factors).transpose()?;
    let keywords = [
        (
            "as_of",
            as_of
                .map(|value| extract_date_iso(value).map(serde_json::Value::String))
                .transpose()?,
        ),
        (
            "weighting",
            weighting.map(|label| serde_json::Value::String(label.to_owned())),
        ),
        ("factors", factors_json),
    ];
    for (key, keyword) in keywords {
        if let Some(keyword) = keyword {
            if fields.contains_key(key) {
                return Err(value_error(format!(
                    "{key} is given both in the spec and as a keyword argument; pass it once"
                )));
            }
            fields.insert(key.to_owned(), keyword);
        }
    }
    serde_json::from_value(serde_json::Value::Object(fields))
        .map_err(|e| serde_json_to_py(e, "invalid return contribution spec"))
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._return_contribution", "ReturnContributionResult")]
#[pyclass(
    name = "ReturnContributionResult",
    module = "finstack_quant.attribution",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub(crate) struct PyReturnContributionResult {
    pub(crate) inner: finstack_quant_attribution::ReturnContributionResult,
}

#[pymethods]
impl PyReturnContributionResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._return_contribution", "ReturnContributionResult.instrument_contribution")]
    #[getter]
    fn instrument_contribution<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.instrument_contribution)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._return_contribution", "ReturnContributionResult.group_contribution")]
    #[getter]
    fn group_contribution<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.group_contribution)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._return_contribution", "ReturnContributionResult.factor_contribution")]
    #[getter]
    fn factor_contribution<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.factor_contribution)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._return_contribution", "ReturnContributionResult.benchmark_relative")]
    #[getter]
    fn benchmark_relative<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .benchmark_relative
            .as_ref()
            .map(|value| serde_to_py(py, value))
            .transpose()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._return_contribution", "ReturnContributionResult.to_group_table")]
    fn to_group_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_group_table().map_err(core_to_py)?)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._return_contribution", "ReturnContributionResult.to_factor_table")]
    fn to_factor_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_factor_table().map_err(core_to_py)?)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._return_contribution", "ReturnContributionResult.to_series")]
    fn to_series(&self) -> PyResult<PyLabeledSeries> {
        let labels: Vec<String> = self
            .inner
            .instrument_contribution
            .iter()
            .map(|row| row.id.clone())
            .collect();
        let values: Vec<f64> = self
            .inner
            .instrument_contribution
            .iter()
            .map(|row| row.contribution)
            .collect();
        Ok(PyLabeledSeries::from_f64("contribution", labels, values)?.with_index_name("id"))
    }
}

crate::bindings::macros::py_getters!(PyReturnContributionResult |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._return_contribution", "ReturnContributionResult.portfolio_return")]
    portfolio_return -> f64 = s.inner.portfolio_return;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._return_contribution", "ReturnContributionResult.specific_return")]
    specific_return -> Option<f64> = s.inner.specific_return;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._return_contribution", "ReturnContributionResult.warnings")]
    warnings -> Vec<String> = s.inner.warnings.clone();
});

crate::bindings::macros::serde_repr!(PyReturnContributionResult, "ReturnContributionResult");

crate::bindings::macros::wire_methods!(
    PyReturnContributionResult,
    finstack_quant_attribution::ReturnContributionResult,
    "ReturnContributionResult",
    module = "finstack_quant.attribution._return_contribution"
);

impl PyReturnContributionResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyReturnContributionResult,
    "ReturnContributionResult",
    module = "finstack_quant.attribution._return_contribution"
);
