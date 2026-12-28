//! `CovenantEngine`, `CovenantWindow`, and `CovenantBreach` wrappers plus
//! `CovenantTemplate` and its expansion into typed specs.

use super::report::PyCovenantReport;
use super::spec::{
    PyComparisonRounding, PyConsequenceConflictPolicy, PyCovenantConsequence, PyCovenantSpec,
    PyCovenantWaiver, PyCureRecord, covenant_value_from_py, opt_covenant_value_to_py,
};
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::dataframe_utils::{
    is_bool_scalar, is_dataframe_like, is_pandas_dataframe, is_pandas_series, is_polars_dataframe,
    materialize_arrow_input, reject_active_mask, reject_duplicate_panel_columns,
    require_polars_module, select_arrow_date_col, select_polars_date_col, table_column_names,
    table_column_to_pylist,
};
use crate::bindings::date_utils::{date_to_py, opt_date_to_py, py_to_date};
use crate::bindings::extract::{label, parse_label};
use crate::bindings::json_bridge::fields_from_py;
use crate::bindings::macros::{py_getters, py_py_getters, serde_getters, serde_repr, wire_methods};
use crate::errors::{core_to_py, key_error, type_error, value_error};
use finstack_quant_covenants::templates::{
    CovenantTemplate, covenant_template as covenant_template_rs,
};
use finstack_quant_covenants::{
    CovenantBreach, CovenantEngine, CovenantScope, CovenantValue, CovenantWindow,
    DatedCovenantReports, DatedMetrics, HashMapMetricSource, IncurrenceAction, TrackingScope,
};
use indexmap::IndexMap;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PySlice};

/// Extract a `dict[str, CovenantValue]` or `pandas.Series` of typed covenant values.
fn extract_metrics(obj: &Bound<'_, PyAny>) -> PyResult<HashMapMetricSource> {
    if is_pandas_series(obj)? {
        let dict = obj.call_method0("to_dict")?;
        return extract_metric_dict(&dict)
            .and_then(|pairs| HashMapMetricSource::from_pairs(pairs).map_err(core_to_py));
    }
    extract_metric_dict(obj)
        .and_then(|pairs| HashMapMetricSource::from_pairs(pairs).map_err(core_to_py))
}

/// Convert a `dict[str, CovenantValue]` into pairs without precision loss.
fn extract_metric_dict(obj: &Bound<'_, PyAny>) -> PyResult<Vec<(String, CovenantValue)>> {
    let dict = obj.cast::<PyDict>().map_err(|_| {
        type_error(format!(
            "metrics must be a dict[str, Money | Decimal | float], got {}",
            obj.get_type()
                .name()
                .map_or_else(|_| "?".to_string(), |n| n.to_string())
        ))
    })?;
    let mut pairs = Vec::with_capacity(dict.len());
    for (key, value) in dict.iter() {
        let key: String = key
            .extract()
            .map_err(|_| value_error("metric keys must be strings"))?;
        let typed = covenant_value_from_py(&value).map_err(|err| {
            if err.is_instance_of::<pyo3::exceptions::PyTypeError>(obj.py()) {
                type_error(format!("Metric '{key}': {err}"))
            } else {
                value_error(format!("Metric '{key}': {err}"))
            }
        })?;
        pairs.push((key, typed));
    }
    Ok(pairs)
}

/// Build an insertion-ordered `dict[str, CovenantReport]` from the engine's `IndexMap`.
fn reports_to_pydict<'py>(
    py: Python<'py>,
    reports: IndexMap<String, finstack_quant_covenants::CovenantReport>,
) -> PyResult<Bound<'py, PyDict>> {
    let dict = PyDict::new(py);
    for (key, inner) in reports {
        dict.set_item(key, PyCovenantReport::from_inner(inner))?;
    }
    Ok(dict)
}

/// Return `true` only for explicit null placeholders (`None`, `pd.NA`, `pd.NaT`),
/// keeping `float('nan')` visible so Rust rejects non-finite observations.
fn is_null_placeholder(obj: &Bound<'_, PyAny>) -> PyResult<bool> {
    if obj.is_none() {
        return Ok(true);
    }
    let name = obj.get_type().name()?;
    Ok(name == "NAType" || name == "NaTType")
}

/// Extract an optional `bool` classification cell from `is_actual_col`.
fn extract_opt_bool(obj: &Bound<'_, PyAny>, col: &str) -> PyResult<Option<bool>> {
    reject_active_mask(obj, col)?;
    if is_null_placeholder(obj)? {
        return Ok(None);
    }
    if !is_bool_scalar(obj) {
        return Err(type_error(format!(
            "column '{col}' must contain bool or None values"
        )));
    }
    Ok(Some(obj.is_truthy()?))
}

/// Read a dated metrics frame (pandas, Polars, or Arrow) into Rust `DatedMetrics` rows,
/// preserving `Money`, `Decimal`, `float`, and optional `is_actual` classification.
pub(crate) fn extract_metric_frame(
    frame: &Bound<'_, PyAny>,
    date_col: Option<&str>,
    is_actual_col: Option<&str>,
) -> PyResult<Vec<DatedMetrics>> {
    const FRAME_TYPE_ERROR: &str =
        "metrics must be a pandas DataFrame, Polars DataFrame, or Arrow table";
    if !is_dataframe_like(frame)? {
        return Err(type_error(FRAME_TYPE_ERROR));
    }
    let py = frame.py();
    let frame = materialize_arrow_input(frame)?;
    let names = table_column_names(&frame)?;
    reject_duplicate_panel_columns(&names, "metrics frame contains duplicate metric columns")?;

    let (date_values, resolved_date_name): (Vec<Bound<'_, PyAny>>, Option<String>) =
        if is_pandas_dataframe(&frame)? {
            match date_col {
                Some(name) => {
                    let pos = names.iter().position(|n| n == name).ok_or_else(|| {
                        key_error(format!("date_col {name:?} not found in metrics frame"))
                    })?;
                    let vals = frame
                        .getattr("iloc")?
                        .get_item((PySlice::full(py), pos))?
                        .call_method0("tolist")?
                        .extract()?;
                    (vals, Some(name.to_owned()))
                }
                None => {
                    let vals = frame.getattr("index")?.call_method0("tolist")?.extract()?;
                    (vals, None)
                }
            }
        } else {
            let date_name = if is_polars_dataframe(&frame)? {
                select_polars_date_col(&require_polars_module(py)?, &frame, &names, date_col)?
                    .ok_or_else(|| {
                        value_error("Polars DataFrame requires a Date/Datetime column or date_col")
                    })?
            } else {
                let pa_types = py.import("pyarrow")?.getattr("types")?;
                select_arrow_date_col(&pa_types, &frame, &names, date_col)?.ok_or_else(|| {
                    value_error("Arrow table requires a Date/Timestamp column or date_col")
                })?
            };
            let vals = table_column_to_pylist(&frame, &date_name)?
                .ok_or_else(|| key_error(format!("missing date column {date_name:?}")))?;
            (vals, Some(date_name))
        };

    if let (Some(actual_name), Some(date_name)) = (is_actual_col, resolved_date_name.as_deref())
        && actual_name == date_name
    {
        return Err(value_error("is_actual_col must differ from date_col"));
    }

    let dates: Vec<_> = date_values
        .iter()
        .map(py_to_date)
        .collect::<PyResult<_>>()?;
    let n_rows = dates.len();

    let actual_flags: Vec<Option<bool>> = match is_actual_col {
        Some(col_name) => {
            let cells = table_column_to_pylist(&frame, col_name)?.ok_or_else(|| {
                key_error(format!(
                    "is_actual_col {col_name:?} not found in metrics frame"
                ))
            })?;
            cells
                .iter()
                .map(|cell| extract_opt_bool(cell, col_name))
                .collect::<PyResult<_>>()?
        }
        None => vec![None; n_rows],
    };

    let metric_cols: Vec<(String, Vec<Bound<'_, PyAny>>)> = names
        .iter()
        .enumerate()
        .filter(|(_, name)| {
            resolved_date_name.as_deref() != Some(name.as_str())
                && is_actual_col != Some(name.as_str())
        })
        .map(|(col_idx, name)| {
            let vals: Vec<Bound<'_, PyAny>> = if is_pandas_dataframe(&frame)? {
                frame
                    .getattr("iloc")?
                    .get_item((PySlice::full(py), col_idx))?
                    .call_method0("tolist")?
                    .extract()?
            } else {
                table_column_to_pylist(&frame, name)?
                    .ok_or_else(|| key_error(format!("missing metric column {name:?}")))?
            };
            Ok((name.clone(), vals))
        })
        .collect::<PyResult<_>>()?;

    let mut rows = Vec::with_capacity(n_rows);
    for (row_idx, date) in dates.into_iter().enumerate() {
        let mut metrics = IndexMap::with_capacity(metric_cols.len());
        for (name, vals) in &metric_cols {
            let cell = &vals[row_idx];
            reject_active_mask(cell, name)?;
            if is_null_placeholder(cell)? {
                continue;
            }
            metrics.insert(name.clone(), covenant_value_from_py(cell)?);
        }
        rows.push(DatedMetrics {
            date,
            is_actual: actual_flags[row_idx],
            metrics,
        });
    }
    Ok(rows)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantWindow")]
#[pyclass(
    name = "CovenantWindow",
    module = "finstack_quant.covenants",
    frozen,
    eq
)]
#[derive(Clone, PartialEq)]
pub(crate) struct PyCovenantWindow {
    pub(crate) inner: CovenantWindow,
}

impl PyCovenantWindow {
    pub(crate) fn from_inner(inner: CovenantWindow) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyCovenantWindow,
    CovenantWindow,
    "CovenantWindow",
    module = "finstack_quant.covenants._engine"
);
py_getters!(PyCovenantWindow("CovenantWindow", module = "finstack_quant.covenants._engine") |s| {
    covenants -> Vec<PyCovenantSpec> = s
        .inner
        .covenants
        .iter()
        .cloned()
        .map(PyCovenantSpec::from_inner)
        .collect();
});
py_py_getters!(PyCovenantWindow("CovenantWindow", module = "finstack_quant.covenants._engine") |s, py, 'py| {
    start -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.start);
    end -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.end);
});
serde_repr!(PyCovenantWindow, "CovenantWindow");

#[pymethods]
impl PyCovenantWindow {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantWindow.__init__")]
    #[new]
    #[pyo3(text_signature = "(start, end, covenants)")]
    fn new(
        start: &Bound<'_, PyAny>,
        end: &Bound<'_, PyAny>,
        covenants: Vec<PyRef<'_, PyCovenantSpec>>,
    ) -> PyResult<Self> {
        Ok(Self::from_inner(CovenantWindow {
            start: py_to_date(start)?,
            end: py_to_date(end)?,
            covenants: covenants.into_iter().map(|s| s.inner.clone()).collect(),
        }))
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantEngine")]
#[pyclass(name = "CovenantEngine", module = "finstack_quant.covenants", eq)]
#[derive(Clone, PartialEq)]
pub(crate) struct PyCovenantEngine {
    pub(crate) inner: CovenantEngine,
}

impl PyCovenantEngine {
    pub(crate) fn from_inner(inner: CovenantEngine) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyCovenantEngine {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantEngine.__init__")]
    #[new]
    #[pyo3(signature = (specs=None))]
    fn new(specs: Option<Vec<PyRef<'_, PyCovenantSpec>>>) -> Self {
        let specs = specs
            .unwrap_or_default()
            .into_iter()
            .map(|spec| spec.inner.clone())
            .collect();
        Self::from_inner(CovenantEngine::new(specs))
    }

    #[staticmethod]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantEngine.from_template")]
    fn from_template(template: &PyCovenantTemplate) -> PyResult<Self> {
        Ok(Self {
            inner: CovenantEngine::from_template(&template.inner).map_err(core_to_py)?,
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantEngine.add_spec")]
    #[pyo3(text_signature = "(spec)")]
    fn add_spec<'py>(
        mut slf: PyRefMut<'py, Self>,
        spec: PyRef<'_, PyCovenantSpec>,
    ) -> PyRefMut<'py, Self> {
        slf.inner.add_spec(spec.inner.clone());
        slf
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantEngine.add_window")]
    #[pyo3(text_signature = "(window)")]
    fn add_window<'py>(
        mut slf: PyRefMut<'py, Self>,
        window: PyRef<'_, PyCovenantWindow>,
    ) -> PyRefMut<'py, Self> {
        slf.inner.add_window(window.inner.clone());
        slf
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantEngine.add_waiver")]
    #[pyo3(text_signature = "(waiver)")]
    fn add_waiver<'py>(
        mut slf: PyRefMut<'py, Self>,
        waiver: PyRef<'_, PyCovenantWaiver>,
    ) -> PyRefMut<'py, Self> {
        slf.inner.add_waiver(waiver.inner.clone());
        slf
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantEngine.validate")]
    fn validate(&self) -> PyResult<()> {
        self.inner.validate().map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantEngine.active_breaches")]
    #[pyo3(text_signature = "($self)")]
    fn active_breaches(&self) -> Vec<PyCovenantBreach> {
        self.inner
            .active_breaches()
            .into_iter()
            .cloned()
            .map(PyCovenantBreach::from_inner)
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantEngine.record_cure")]
    #[pyo3(text_signature = "($self, episode_id, record)")]
    fn record_cure(&mut self, episode_id: &str, record: PyRef<'_, PyCureRecord>) -> PyResult<()> {
        self.inner
            .record_cure(episode_id, record.inner.clone())
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantEngine.evaluate")]
    #[pyo3(text_signature = "($self, metrics, as_of, scope)")]
    fn evaluate<'py>(
        &self,
        py: Python<'py>,
        metrics: &Bound<'py, PyAny>,
        as_of: &Bound<'py, PyAny>,
        scope: &str,
    ) -> PyResult<Bound<'py, PyDict>> {
        let as_of = py_to_date(as_of)?;
        let scope = parse_label::<CovenantScope>(scope, "scope")?;
        let source = extract_metrics(metrics)?;
        let reports = py.detach(|| {
            self.inner
                .evaluate(&source, as_of, scope)
                .map_err(core_to_py)
        })?;
        reports_to_pydict(py, reports)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantEngine.evaluate_and_track")]
    #[pyo3(
        signature = (metrics, as_of, scope, *, action_id=None, occurrence_date=None),
        text_signature = "($self, metrics, as_of, scope, *, action_id=None, occurrence_date=None)"
    )]
    fn evaluate_and_track<'py>(
        &mut self,
        py: Python<'py>,
        metrics: &Bound<'py, PyAny>,
        as_of: &Bound<'py, PyAny>,
        scope: &str,
        action_id: Option<String>,
        occurrence_date: Option<&Bound<'py, PyAny>>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let scope = parse_label::<CovenantScope>(scope, "scope")?;
        let tracking = match scope {
            CovenantScope::Maintenance => {
                if action_id.is_some() || occurrence_date.is_some() {
                    return Err(value_error(
                        "maintenance evaluate_and_track must not pass action_id or occurrence_date",
                    ));
                }
                TrackingScope::Maintenance
            }
            CovenantScope::Incurrence => {
                let Some(action_id) = action_id else {
                    return Err(value_error(
                        "incurrence evaluate_and_track requires action_id and occurrence_date",
                    ));
                };
                let Some(occurrence_date) = occurrence_date else {
                    return Err(value_error(
                        "incurrence evaluate_and_track requires action_id and occurrence_date",
                    ));
                };
                TrackingScope::Incurrence(IncurrenceAction {
                    action_id,
                    occurrence_date: py_to_date(occurrence_date)?,
                })
            }
        };
        let as_of = py_to_date(as_of)?;
        let source = extract_metrics(metrics)?;
        let reports = py.detach(|| {
            self.inner
                .evaluate_and_track(&source, as_of, tracking)
                .map_err(core_to_py)
        })?;
        reports_to_pydict(py, reports)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantEngine.evaluate_series")]
    #[pyo3(
        signature = (metrics, scope, *, date_col=None, is_actual_col=None),
        text_signature = "($self, metrics, scope, *, date_col=None, is_actual_col=None)"
    )]
    fn evaluate_series<'py>(
        &self,
        py: Python<'py>,
        metrics: &Bound<'py, PyAny>,
        scope: &str,
        date_col: Option<&str>,
        is_actual_col: Option<&str>,
    ) -> PyResult<PyArrowTable> {
        let scope = parse_label::<CovenantScope>(scope, "scope")?;
        let rows = extract_metric_frame(metrics, date_col, is_actual_col)?;
        let table = py
            .detach(|| {
                let evaluated = self.inner.evaluate_series(&rows, scope)?;
                DatedCovenantReports::to_table(&evaluated)
            })
            .map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }

    fn __len__(&self) -> usize {
        self.inner.specs.len()
    }
}

serde_repr!(PyCovenantEngine, "CovenantEngine");

wire_methods!(
    PyCovenantEngine,
    CovenantEngine,
    "CovenantEngine",
    module = "finstack_quant.covenants._engine",
    rust_json
);
py_getters!(PyCovenantEngine("CovenantEngine", module = "finstack_quant.covenants._engine") |s| {
    specs -> Vec<PyCovenantSpec> = s
        .inner
        .specs
        .iter()
        .cloned()
        .map(PyCovenantSpec::from_inner)
        .collect();
    windows -> Vec<PyCovenantWindow> = s
        .inner
        .windows
        .iter()
        .cloned()
        .map(PyCovenantWindow::from_inner)
        .collect();
    waivers -> Vec<PyCovenantWaiver> = s
        .inner
        .waivers
        .iter()
        .cloned()
        .map(PyCovenantWaiver::from_inner)
        .collect();
    breach_history -> Vec<PyCovenantBreach> = s
        .inner
        .breach_history
        .iter()
        .cloned()
        .map(PyCovenantBreach::from_inner)
        .collect();
});
serde_getters!(
    PyCovenantEngine(
        "CovenantEngine",
        module = "finstack_quant.covenants._engine"
    ) | s
        | {
            tracking_log = &s.inner.tracking_log;
        }
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantBreach")]
#[pyclass(
    name = "CovenantBreach",
    module = "finstack_quant.covenants",
    frozen,
    eq
)]
#[derive(Clone, PartialEq)]
pub(crate) struct PyCovenantBreach {
    pub(crate) inner: CovenantBreach,
}

impl PyCovenantBreach {
    pub(crate) fn from_inner(inner: CovenantBreach) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyCovenantBreach,
    CovenantBreach,
    "CovenantBreach",
    module = "finstack_quant.covenants._engine",
    rust_json
);
py_getters!(PyCovenantBreach("CovenantBreach", module = "finstack_quant.covenants._engine") |s| {
    episode_id -> &str = &s.inner.episode_id;
    covenant_id -> &str = &s.inner.covenant_id;
    scope -> PyResult<String> = label(&s.inner.scope);
    action_id -> Option<&str> = s.inner.action_id.as_deref();
    covenant_type -> &str = &s.inner.covenant_type;
    bound_kind -> PyResult<Option<String>> = s.inner.bound_kind.as_ref().map(label).transpose();
    threshold_source -> PyResult<Option<String>> = s.inner.threshold_source.as_ref().map(label).transpose();
    indeterminate_reason -> PyResult<Option<String>> = s.inner.indeterminate_reason.as_ref().map(label).transpose();
    applied_rounding -> Option<PyComparisonRounding> = s.inner.applied_rounding.map(PyComparisonRounding::from_inner);
    cure -> Option<PyCureRecord> = s.inner.cure.clone().map(PyCureRecord::from_inner);
    is_cured -> bool = s.inner.is_cured();
    consequences -> Vec<PyCovenantConsequence> = s
        .inner
        .consequences
        .iter()
        .cloned()
        .map(PyCovenantConsequence::from_inner)
        .collect();
});
py_py_getters!(PyCovenantBreach("CovenantBreach", module = "finstack_quant.covenants._engine") |s, py, 'py| {
    breach_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.breach_date);
    cure_deadline -> PyResult<Option<Bound<'py, PyAny>>> = opt_date_to_py(py, s.inner.cure_deadline());
    actual_value -> PyResult<Option<Bound<'py, PyAny>>> = opt_covenant_value_to_py(py, s.inner.actual_value);
    threshold -> PyResult<Option<Bound<'py, PyAny>>> = opt_covenant_value_to_py(py, s.inner.threshold);
});
serde_getters!(
    PyCovenantBreach(
        "CovenantBreach",
        module = "finstack_quant.covenants._engine"
    ) | s
        | {
            cure_rule = &s.inner.cure_rule;
            consequence_applications = &s.inner.consequence_applications;
        }
);
serde_repr!(PyCovenantBreach, "CovenantBreach");

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantTemplate")]
#[pyclass(
    name = "CovenantTemplate",
    module = "finstack_quant.covenants",
    frozen,
    eq,
    from_py_object
)]
#[derive(Clone, PartialEq)]
pub(crate) struct PyCovenantTemplate {
    pub(crate) inner: CovenantTemplate,
}

impl PyCovenantTemplate {
    pub(crate) fn from_inner(inner: CovenantTemplate) -> Self {
        Self { inner }
    }
}

fn build_template(
    py: Python<'_>,
    kind: &str,
    pairs: &[(&str, &Bound<'_, PyAny>)],
) -> PyResult<PyCovenantTemplate> {
    let dict = PyDict::new(py);
    dict.set_item("kind", kind)?;
    for (k, v) in pairs {
        dict.set_item(*k, *v)?;
    }
    let inner: CovenantTemplate = fields_from_py(py, Some(&dict), "CovenantTemplate")?;
    let _ = covenant_template_rs(&inner).map_err(core_to_py)?;
    Ok(PyCovenantTemplate::from_inner(inner))
}

#[pymethods]
impl PyCovenantTemplate {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantTemplate.lbo_standard")]
    #[staticmethod]
    #[pyo3(
        signature = (*, debt_to_ebitda, interest_coverage, fixed_charge_coverage, max_capex, conflict_policy),
        text_signature = "(*, debt_to_ebitda, interest_coverage, fixed_charge_coverage, max_capex, conflict_policy)"
    )]
    fn lbo_standard(
        py: Python<'_>,
        debt_to_ebitda: &Bound<'_, PyAny>,
        interest_coverage: &Bound<'_, PyAny>,
        fixed_charge_coverage: &Bound<'_, PyAny>,
        max_capex: &Bound<'_, PyAny>,
        conflict_policy: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        build_template(
            py,
            "lbo_standard",
            &[
                ("debt_to_ebitda", debt_to_ebitda),
                ("interest_coverage", interest_coverage),
                ("fixed_charge_coverage", fixed_charge_coverage),
                ("max_capex", max_capex),
                ("conflict_policy", conflict_policy),
            ],
        )
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantTemplate.cov_lite")]
    #[staticmethod]
    #[pyo3(
        signature = (*, total_leverage, senior_leverage, negative_restriction, conflict_policy),
        text_signature = "(*, total_leverage, senior_leverage, negative_restriction, conflict_policy)"
    )]
    fn cov_lite(
        py: Python<'_>,
        total_leverage: &Bound<'_, PyAny>,
        senior_leverage: &Bound<'_, PyAny>,
        negative_restriction: &Bound<'_, PyAny>,
        conflict_policy: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        build_template(
            py,
            "cov_lite",
            &[
                ("total_leverage", total_leverage),
                ("senior_leverage", senior_leverage),
                ("negative_restriction", negative_restriction),
                ("conflict_policy", conflict_policy),
            ],
        )
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantTemplate.real_estate")]
    #[staticmethod]
    #[pyo3(
        signature = (*, min_dscr, min_debt_yield, max_ltv, conflict_policy),
        text_signature = "(*, min_dscr, min_debt_yield, max_ltv, conflict_policy)"
    )]
    fn real_estate(
        py: Python<'_>,
        min_dscr: &Bound<'_, PyAny>,
        min_debt_yield: &Bound<'_, PyAny>,
        max_ltv: &Bound<'_, PyAny>,
        conflict_policy: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        build_template(
            py,
            "real_estate",
            &[
                ("min_dscr", min_dscr),
                ("min_debt_yield", min_debt_yield),
                ("max_ltv", max_ltv),
                ("conflict_policy", conflict_policy),
            ],
        )
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantTemplate.project_finance")]
    #[staticmethod]
    #[pyo3(
        signature = (*, dscr_tiers, min_liquidity, max_net_leverage, conflict_policy),
        text_signature = "(*, dscr_tiers, min_liquidity, max_net_leverage, conflict_policy)"
    )]
    fn project_finance(
        py: Python<'_>,
        dscr_tiers: &Bound<'_, PyAny>,
        min_liquidity: &Bound<'_, PyAny>,
        max_net_leverage: &Bound<'_, PyAny>,
        conflict_policy: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        build_template(
            py,
            "project_finance",
            &[
                ("dscr_tiers", dscr_tiers),
                ("min_liquidity", min_liquidity),
                ("max_net_leverage", max_net_leverage),
                ("conflict_policy", conflict_policy),
            ],
        )
    }
}

py_getters!(PyCovenantTemplate("CovenantTemplate", module = "finstack_quant.covenants._engine") |s| {
    kind -> &'static str = s.inner.kind();
    conflict_policy -> PyConsequenceConflictPolicy =
        PyConsequenceConflictPolicy::from_inner(s.inner.conflict_policy());
});

serde_repr!(PyCovenantTemplate, "CovenantTemplate");

wire_methods!(
    PyCovenantTemplate,
    CovenantTemplate,
    "CovenantTemplate",
    module = "finstack_quant.covenants._engine",
    rust_json
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "covenant_template")]
#[pyfunction]
#[pyo3(text_signature = "(template)")]
pub(crate) fn covenant_template(template: PyCovenantTemplate) -> PyResult<Vec<PyCovenantSpec>> {
    covenant_template_rs(&template.inner)
        .map_err(core_to_py)
        .map(|specs| specs.into_iter().map(PyCovenantSpec::from_inner).collect())
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "reports_table")]
#[pyfunction]
#[pyo3(text_signature = "(reports)")]
pub(crate) fn reports_table(reports: &Bound<'_, PyDict>) -> PyResult<PyArrowTable> {
    let reports = reports
        .iter()
        .map(|(key, report)| {
            Ok((
                key.extract::<String>()?,
                report.extract::<PyRef<'_, PyCovenantReport>>()?,
            ))
        })
        .collect::<PyResult<Vec<_>>>()?;
    let table = finstack_quant_covenants::reports_table(
        reports
            .iter()
            .map(|(key, report)| (key.as_str(), &report.inner)),
    )
    .map_err(core_to_py)?;
    PyArrowTable::from_envelope(&table)
}
