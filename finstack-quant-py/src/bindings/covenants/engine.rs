//! `CovenantEngine` and `CovenantBreach` wrappers plus `CovenantTemplate` and
//! its expansion into typed specs.

use super::report::PyCovenantReport;
use super::spec::{PyCovenantSpec, PyCovenantWaiver};
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::errors::{core_to_py, value_error};
use finstack_quant_covenants::templates::{
    CovenantTemplate, covenant_template as covenant_template_rs,
};
use finstack_quant_covenants::{
    CovenantBreach, CovenantEngine, DatedCovenantReports, DatedMetrics, HashMapMetricSource,
};
use indexmap::IndexMap;
use pyo3::prelude::*;
use pyo3::types::PyDict;

/// Extract a ``dict[str, float]`` or ``pandas.Series`` (mapping metric ids)
/// of metric values.
pub(crate) fn extract_metrics(obj: &Bound<'_, PyAny>) -> PyResult<HashMapMetricSource> {
    if crate::bindings::dataframe_utils::is_pandas_series(obj)? {
        let dict = obj.call_method0("to_dict")?;
        return extract_metric_dict(&dict).map(HashMapMetricSource::from_pairs);
    }
    extract_metric_dict(obj).map(HashMapMetricSource::from_pairs)
}

/// Convert a ``dict[str, float]`` of metric values into pairs.
pub(crate) fn extract_metric_dict(obj: &Bound<'_, PyAny>) -> PyResult<Vec<(String, f64)>> {
    let dict = obj.cast::<PyDict>().map_err(|_| {
        crate::errors::type_error(format!(
            "metrics must be a dict[str, float], got {}",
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
        if value.is_instance_of::<pyo3::types::PyBool>() {
            return Err(value_error(format!(
                "Metric '{key}' must be a number, got bool"
            )));
        }
        let number: f64 = value
            .extract()
            .map_err(|_| value_error(format!("Metric '{key}' must be a number")))?;
        pairs.push((key, number));
    }
    Ok(pairs)
}

/// Build an insertion-ordered ``dict[str, CovenantReport]`` from the engine's
/// ``IndexMap`` so the Python dict follows spec order.
pub(crate) fn reports_to_pydict<'py>(
    py: Python<'py>,
    reports: IndexMap<String, finstack_quant_covenants::CovenantReport>,
) -> PyResult<Bound<'py, PyDict>> {
    let dict = PyDict::new(py);
    for (key, inner) in reports {
        dict.set_item(key, PyCovenantReport { inner })?;
    }
    Ok(dict)
}

/// Read a dated metrics frame (pandas, Polars, or Arrow) into Rust `DatedMetrics` rows.
///
/// Cells are preserved for canonical Rust validation. Duplicate metric
/// columns are rejected rather than silently overwriting observations.
pub(crate) fn extract_metric_frame(
    frame: &Bound<'_, PyAny>,
    date_col: Option<&str>,
) -> PyResult<Vec<DatedMetrics>> {
    use crate::bindings::dataframe_utils::{
        extract_dataframe_panel, is_dataframe_like, materialize_arrow_input,
        reject_duplicate_panel_columns, table_column_names,
    };
    const FRAME_TYPE_ERROR: &str =
        "metrics must be a pandas DataFrame, Polars DataFrame, or Arrow table";
    if !is_dataframe_like(frame)? {
        return Err(crate::errors::type_error(FRAME_TYPE_ERROR));
    }
    let frame = materialize_arrow_input(frame)?;
    let names = table_column_names(&frame)?;
    reject_duplicate_panel_columns(&names, "metrics frame contains duplicate metric columns")?;
    let panel = extract_dataframe_panel(&frame, date_col, FRAME_TYPE_ERROR)?;
    Ok(panel
        .dates
        .into_iter()
        .enumerate()
        .map(|(row_idx, date)| DatedMetrics {
            date,
            metrics: panel
                .ticker_names
                .iter()
                .zip(&panel.columns)
                .map(|(name, values)| (name.clone(), values[row_idx]))
                .collect(),
        })
        .collect())
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantEngine")]
#[pyclass(
    name = "CovenantEngine",
    module = "finstack_quant.covenants",
    eq,
    skip_from_py_object
)]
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
            inner: finstack_quant_covenants::CovenantEngine::from_template(&template.inner)
                .map_err(crate::errors::core_to_py)?,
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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantEngine.evaluate")]
    #[pyo3(text_signature = "(metrics, as_of)")]
    fn evaluate<'py>(
        &self,
        py: Python<'py>,
        metrics: &Bound<'py, PyAny>,
        as_of: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let as_of = py_to_date(as_of)?;
        let source = extract_metrics(metrics)?;
        let reports = py.detach(|| self.inner.evaluate(&source, as_of).map_err(core_to_py))?;
        reports_to_pydict(py, reports)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantEngine.evaluate_and_track")]
    #[pyo3(text_signature = "(metrics, as_of, scope)")]
    fn evaluate_and_track<'py>(
        &mut self,
        py: Python<'py>,
        metrics: &Bound<'py, PyAny>,
        as_of: &Bound<'py, PyAny>,
        scope: &str,
    ) -> PyResult<Bound<'py, PyDict>> {
        let scope = crate::bindings::extract::parse_label::<finstack_quant_covenants::CovenantScope>(
            scope, "scope",
        )?;
        let as_of = py_to_date(as_of)?;
        let source = extract_metrics(metrics)?;
        let reports = py.detach(|| {
            self.inner
                .evaluate_and_track(&source, as_of, scope)
                .map_err(core_to_py)
        })?;
        reports_to_pydict(py, reports)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantEngine.evaluate_series")]
    #[pyo3(signature = (metrics, *, date_col=None), text_signature = "(metrics, *, date_col=None)")]
    fn evaluate_series<'py>(
        &self,
        py: Python<'py>,
        metrics: &Bound<'py, PyAny>,
        date_col: Option<&str>,
    ) -> PyResult<PyArrowTable> {
        let rows = extract_metric_frame(metrics, date_col)?;
        let table = py
            .detach(|| {
                let evaluated = self.inner.evaluate_series(&rows)?;
                DatedCovenantReports::to_table(&evaluated)
            })
            .map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }

    fn __len__(&self) -> usize {
        self.inner.specs.len()
    }
}

crate::bindings::macros::serde_repr!(PyCovenantEngine, "CovenantEngine");

crate::bindings::macros::wire_methods!(
    PyCovenantEngine,
    CovenantEngine,
    "CovenantEngine",
    module = "finstack_quant.covenants._engine",
    validate
);
crate::bindings::macros::py_getters!(PyCovenantEngine |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantEngine.specs")]
    specs -> Vec<PyCovenantSpec> = s
        .inner
        .specs
        .iter()
        .cloned()
        .map(PyCovenantSpec::from_inner)
        .collect();

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantEngine.waivers")]
    waivers -> Vec<PyCovenantWaiver> = s
        .inner
        .waivers
        .iter()
        .cloned()
        .map(PyCovenantWaiver::from_inner)
        .collect();

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantEngine.breach_history")]
    breach_history -> Vec<PyCovenantBreach> = s
        .inner
        .breach_history
        .iter()
        .cloned()
        .map(PyCovenantBreach::from_inner)
        .collect();
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantBreach")]
#[pyclass(
    name = "CovenantBreach",
    module = "finstack_quant.covenants",
    frozen,
    eq,
    skip_from_py_object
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

crate::bindings::macros::wire_methods!(
    PyCovenantBreach,
    CovenantBreach,
    "CovenantBreach",
    module = "finstack_quant.covenants._engine"
);
crate::bindings::macros::py_getters!(PyCovenantBreach |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantBreach.covenant_id")]
    covenant_id -> &str = &s.inner.covenant_id;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantBreach.covenant_type")]
    covenant_type -> &str = &s.inner.covenant_type;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantBreach.actual_value")]
    actual_value -> Option<f64> = s.inner.actual_value;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantBreach.threshold")]
    threshold -> Option<f64> = s.inner.threshold;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantBreach.is_cured")]
    is_cured -> bool = s.inner.is_cured;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantBreach.consequences")]
    consequences -> Vec<super::spec::PyCovenantConsequence> = s
        .inner
        .consequences
        .iter()
        .cloned()
        .map(super::spec::PyCovenantConsequence::from_inner)
        .collect();

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantBreach.applied_consequences")]
    applied_consequences -> Vec<super::spec::PyCovenantConsequence> = s
        .inner
        .applied_consequences
        .iter()
        .cloned()
        .map(super::spec::PyCovenantConsequence::from_inner)
        .collect();
});

#[pymethods]
impl PyCovenantBreach {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantBreach.breach_date")]
    #[getter]
    fn breach_date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.breach_date)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantBreach.cure_deadline")]
    #[getter]
    fn cure_deadline<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .cure_deadline
            .map(|date| date_to_py(py, date))
            .transpose()
    }
}

crate::bindings::macros::serde_repr!(PyCovenantBreach, "CovenantBreach");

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

#[pymethods]
impl PyCovenantTemplate {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantTemplate.lbo_standard")]
    #[staticmethod]
    #[pyo3(
        text_signature = "(initial_leverage, interest_coverage, fixed_charge_coverage, max_capex)"
    )]
    fn lbo_standard(
        initial_leverage: f64,
        interest_coverage: f64,
        fixed_charge_coverage: f64,
        max_capex: f64,
    ) -> Self {
        Self {
            inner: CovenantTemplate::LboStandard {
                initial_leverage,
                interest_coverage,
                fixed_charge_coverage,
                max_capex,
            },
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantTemplate.cov_lite")]
    #[staticmethod]
    #[pyo3(text_signature = "(max_leverage, max_senior_leverage)")]
    fn cov_lite(max_leverage: f64, max_senior_leverage: f64) -> Self {
        Self {
            inner: CovenantTemplate::CovLite {
                max_leverage,
                max_senior_leverage,
            },
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantTemplate.real_estate")]
    #[staticmethod]
    #[pyo3(text_signature = "(min_dscr, min_debt_yield, max_ltv)")]
    fn real_estate(min_dscr: f64, min_debt_yield: f64, max_ltv: f64) -> Self {
        Self {
            inner: CovenantTemplate::RealEstate {
                min_dscr,
                min_debt_yield,
                max_ltv,
            },
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantTemplate.project_finance")]
    #[staticmethod]
    #[pyo3(
        text_signature = "(min_dscr, distribution_lockup_dscr, min_liquidity, max_net_leverage)"
    )]
    fn project_finance(
        min_dscr: f64,
        distribution_lockup_dscr: f64,
        min_liquidity: f64,
        max_net_leverage: f64,
    ) -> Self {
        Self {
            inner: CovenantTemplate::ProjectFinance {
                min_dscr,
                distribution_lockup_dscr,
                min_liquidity,
                max_net_leverage,
            },
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._engine", "CovenantTemplate.kind")]
    #[getter]
    fn kind(&self) -> &'static str {
        self.inner.kind()
    }
}

crate::bindings::macros::serde_repr!(PyCovenantTemplate, "CovenantTemplate");

crate::bindings::macros::wire_methods!(
    PyCovenantTemplate,
    CovenantTemplate,
    "CovenantTemplate",
    module = "finstack_quant.covenants._engine"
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
