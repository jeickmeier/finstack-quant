//! DCF valuation results, sensitivity grids, and Monte Carlo distributions.

use super::inputs::{PyCorporateDcfRequest, PyEquityBridge};
use crate::bindings::core::money::PyMoney;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::{tabular_methods, wire_methods};
use crate::bindings::statements::evaluator::PyStatementResult;
use crate::bindings::statements::types::PyFinancialModelSpec;
use crate::errors::{core_to_py, statements_to_py, value_error};
use finstack_quant_core::table::TableColumnData;
use finstack_quant_statements_analytics::analysis::DcfDistributionResult;
use finstack_quant_statements_analytics::analysis::{
    CorporateValuationResult, DcfSensitivityEndpoint, DcfSensitivityPair, DcfShockReport,
};
use finstack_quant_statements_analytics::analysis::{
    DcfSensitivityGridResult, DcfSensitivityGridSpec,
};
use pyo3::prelude::*;

#[pyclass(
    name = "DcfSensitivityGridSpec",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "DcfSensitivityGridSpec")]
#[derive(Clone)]
pub(super) struct PyDcfSensitivityGridSpec {
    inner: DcfSensitivityGridSpec,
}

crate::bindings::macros::serde_repr!(PyDcfSensitivityGridSpec, "DcfSensitivityGridSpec");

crate::bindings::macros::py_getters!(PyDcfSensitivityGridSpec |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "DcfSensitivityGridSpec.wacc_values")]
    wacc_values -> Vec<f64> = s.inner.wacc_values.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "DcfSensitivityGridSpec.terminal_values")]
    terminal_values -> Vec<f64> = s.inner.terminal_values.clone();
});
crate::bindings::macros::wire_methods!(
    PyDcfSensitivityGridSpec,
    DcfSensitivityGridSpec,
    "DcfSensitivityGridSpec",
    module = "finstack_quant.statements_analytics._valuation.sensitivity",
    validate_with = statements_to_py
);

#[pymethods]
impl PyDcfSensitivityGridSpec {
    #[new]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "DcfSensitivityGridSpec.__init__")]
    fn new(wacc_values: Vec<f64>, terminal_values: Vec<f64>) -> PyResult<Self> {
        let inner = DcfSensitivityGridSpec {
            wacc_values,
            terminal_values,
        };
        inner.validate().map_err(statements_to_py)?;
        Ok(Self { inner })
    }
}

#[pyclass(
    name = "DcfSensitivityGridResult",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "DcfSensitivityGridResult")]
#[derive(Clone)]
pub(super) struct PyDcfSensitivityGridResult {
    inner: DcfSensitivityGridResult,
}

crate::bindings::macros::serde_repr!(PyDcfSensitivityGridResult, "DcfSensitivityGridResult");
crate::bindings::macros::wire_methods!(
    PyDcfSensitivityGridResult,
    DcfSensitivityGridResult,
    "DcfSensitivityGridResult",
    module = "finstack_quant.statements_analytics._valuation.sensitivity"
);

#[pymethods]
impl PyDcfSensitivityGridResult {
    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "DcfSensitivityGridResult.baseline_enterprise_value")]
    fn baseline_enterprise_value(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.baseline_enterprise_value)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "DcfSensitivityGridResult.to_pandas")]
    fn to_pandas<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        let columns = pyo3::types::PyDict::new(py);
        for (level, column) in self
            .inner
            .axes
            .terminal_values
            .iter()
            .zip(table.columns.into_iter().skip(1))
        {
            let TableColumnData::NullableFloat64(values) = column.data else {
                return Err(value_error(
                    "expected nullable enterprise values in DCF grid",
                ));
            };
            columns.set_item(*level, values)?;
        }
        let kwargs = pyo3::types::PyDict::new(py);
        kwargs.set_item("index", &self.inner.axes.wacc_values)?;
        kwargs.set_item("columns", &self.inner.axes.terminal_values)?;
        py.import("pandas")?
            .getattr("DataFrame")?
            .call((columns,), Some(&kwargs))
    }
}

impl PyDcfSensitivityGridResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyDcfSensitivityGridResult,
    "DcfSensitivityGridResult",
    module = "finstack_quant.statements_analytics._valuation.sensitivity",
    custom_pandas
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "dcf_sensitivity_on_results")]
#[pyfunction]
pub(super) fn dcf_sensitivity_on_results<'py>(
    py: Python<'py>,
    model: PyRef<'py, PyFinancialModelSpec>,
    results: PyRef<'py, PyStatementResult>,
    request: &PyCorporateDcfRequest,
    shocks: &Bound<'py, PyAny>,
) -> PyResult<PyDcfShockReport> {
    let model = &model.inner;
    let results = &results.inner;
    let request = &request.inner;
    let shocks = crate::bindings::module_utils::py_to_serde(py, shocks, "DCF shocks")?;
    let report = py
        .detach(move || {
            finstack_quant_statements_analytics::analysis::dcf_sensitivity_on_results(
                model, results, request, &shocks,
            )
        })
        .map_err(statements_to_py)?;
    Ok(PyDcfShockReport { inner: report })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "dcf_sensitivity_grid")]
#[pyfunction]
pub(super) fn dcf_sensitivity_grid<'py>(
    py: Python<'py>,
    model: PyRef<'py, PyFinancialModelSpec>,
    results: PyRef<'py, PyStatementResult>,
    request: &PyCorporateDcfRequest,
    axes: &PyDcfSensitivityGridSpec,
) -> PyResult<PyDcfSensitivityGridResult> {
    let model = &model.inner;
    let results = &results.inner;
    let request = &request.inner;
    let axes = &axes.inner;
    let inner = py
        .detach(move || {
            finstack_quant_statements_analytics::analysis::dcf_sensitivity_grid(
                model, results, request, axes,
            )
        })
        .map_err(statements_to_py)?;
    Ok(PyDcfSensitivityGridResult { inner })
}

#[pyclass(
    name = "DcfDistributionResult",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "DcfDistributionResult")]
#[derive(Clone)]
pub(super) struct PyDcfDistributionResult {
    inner: DcfDistributionResult,
}

crate::bindings::macros::serde_repr!(PyDcfDistributionResult, "DcfDistributionResult");
crate::bindings::macros::wire_methods!(
    PyDcfDistributionResult,
    DcfDistributionResult,
    "DcfDistributionResult",
    module = "finstack_quant.statements_analytics._valuation.sensitivity"
);

#[pymethods]
impl PyDcfDistributionResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "DcfDistributionResult.quantiles_to_table")]
    fn quantiles_to_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.quantiles_to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

impl PyDcfDistributionResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyDcfDistributionResult,
    "DcfDistributionResult",
    module = "finstack_quant.statements_analytics._valuation.sensitivity"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "evaluate_dcf_monte_carlo")]
#[pyfunction]
pub(super) fn evaluate_dcf_monte_carlo<'py>(
    py: Python<'py>,
    model: PyRef<'py, PyFinancialModelSpec>,
    results: PyRef<'py, PyStatementResult>,
    paths: &crate::bindings::statements::monte_carlo::PyMonteCarloResults,
    request: &PyCorporateDcfRequest,
) -> PyResult<PyDcfDistributionResult> {
    let model = &model.inner;
    let results = &results.inner;
    let paths = &paths.inner;
    let request = &request.inner;
    let inner = py
        .detach(move || {
            finstack_quant_statements_analytics::analysis::evaluate_dcf_monte_carlo(
                model, results, paths, request,
            )
        })
        .map_err(statements_to_py)?;
    Ok(PyDcfDistributionResult { inner })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "CorporateValuationResult")]
#[pyclass(
    name = "CorporateValuationResult",
    module = "finstack_quant.statements_analytics",
    from_py_object
)]
#[derive(Clone)]
pub struct PyCorporateValuationResult {
    pub(crate) inner: CorporateValuationResult,
}

crate::bindings::macros::serde_repr!(
    PyCorporateValuationResult,
    "CorporateValuationResult",
    field_order
);

#[pymethods]
impl PyCorporateValuationResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "CorporateValuationResult.equity_value")]
    #[getter]
    fn equity_value(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.equity_value)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "CorporateValuationResult.enterprise_value")]
    #[getter]
    fn enterprise_value(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.enterprise_value)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "CorporateValuationResult.net_debt")]
    #[getter]
    fn net_debt(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.net_debt)
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "CorporateValuationResult.other_equity_claims")]
    fn other_equity_claims(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.other_equity_claims)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "CorporateValuationResult.valuation_discount")]
    #[getter]
    fn valuation_discount(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.valuation_discount)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "CorporateValuationResult.terminal_value_pv")]
    #[getter]
    fn terminal_value_pv(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.terminal_value_pv)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "CorporateValuationResult.equity_value_per_share")]
    #[getter]
    fn equity_value_per_share(&self) -> Option<f64> {
        self.inner.equity_value_per_share
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "CorporateValuationResult.diluted_shares")]
    #[getter]
    fn diluted_shares(&self) -> Option<f64> {
        self.inner.diluted_shares
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "CorporateValuationResult.wacc")]
    #[getter]
    fn wacc(&self) -> Option<f64> {
        self.inner.wacc
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "CorporateValuationResult.periods")]
    #[getter]
    fn periods<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.periods)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "CorporateValuationResult.pv_explicit")]
    #[getter]
    fn pv_explicit(&self) -> Option<PyMoney> {
        self.inner.pv_explicit.map(PyMoney::from_inner)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "CorporateValuationResult.terminal_value")]
    #[getter]
    fn terminal_value(&self) -> Option<PyMoney> {
        self.inner.terminal_value.map(PyMoney::from_inner)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "CorporateValuationResult.terminal_discount_years")]
    #[getter]
    fn terminal_discount_years(&self) -> Option<f64> {
        self.inner.terminal_discount_years
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "CorporateValuationResult.equity_bridge")]
    #[getter]
    fn equity_bridge(&self) -> Option<PyEquityBridge> {
        self.inner
            .equity_bridge
            .clone()
            .map(|inner| PyEquityBridge { inner })
    }
}

wire_methods!(
    PyCorporateValuationResult,
    CorporateValuationResult,
    "CorporateValuationResult",
    module = "finstack_quant.statements_analytics._valuation.sensitivity"
);

impl PyCorporateValuationResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyCorporateValuationResult,
    "CorporateValuationResult",
    module = "finstack_quant.statements_analytics._valuation.sensitivity"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "DcfSensitivityEndpoint")]
#[pyclass(
    name = "DcfSensitivityEndpoint",
    module = "finstack_quant.statements_analytics",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub(super) struct PyDcfSensitivityEndpoint {
    inner: DcfSensitivityEndpoint,
}

crate::bindings::macros::serde_repr!(PyDcfSensitivityEndpoint, "DcfSensitivityEndpoint");

#[pymethods]
impl PyDcfSensitivityEndpoint {
    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "DcfSensitivityEndpoint.status")]
    fn status(&self) -> &'static str {
        match self.inner {
            DcfSensitivityEndpoint::Priced { .. } => "priced",
            DcfSensitivityEndpoint::Unavailable { .. } => "unavailable",
        }
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "DcfSensitivityEndpoint.level")]
    fn level(&self) -> f64 {
        match self.inner {
            DcfSensitivityEndpoint::Priced { level, .. }
            | DcfSensitivityEndpoint::Unavailable { level, .. } => level,
        }
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "DcfSensitivityEndpoint.enterprise_value")]
    fn enterprise_value(&self) -> Option<PyMoney> {
        match self.inner {
            DcfSensitivityEndpoint::Priced {
                enterprise_value, ..
            } => Some(PyMoney::from_inner(enterprise_value)),
            DcfSensitivityEndpoint::Unavailable { .. } => None,
        }
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "DcfSensitivityEndpoint.change")]
    fn change(&self) -> Option<PyMoney> {
        match self.inner {
            DcfSensitivityEndpoint::Priced { change, .. } => Some(PyMoney::from_inner(change)),
            DcfSensitivityEndpoint::Unavailable { .. } => None,
        }
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "DcfSensitivityEndpoint.reason")]
    fn reason(&self) -> Option<&str> {
        match &self.inner {
            DcfSensitivityEndpoint::Priced { .. } => None,
            DcfSensitivityEndpoint::Unavailable { reason, .. } => Some(reason),
        }
    }
}

wire_methods!(
    PyDcfSensitivityEndpoint,
    DcfSensitivityEndpoint,
    "DcfSensitivityEndpoint",
    module = "finstack_quant.statements_analytics._valuation.sensitivity"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "DcfSensitivityPair")]
#[pyclass(
    name = "DcfSensitivityPair",
    module = "finstack_quant.statements_analytics",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub(super) struct PyDcfSensitivityPair {
    inner: DcfSensitivityPair,
}

crate::bindings::macros::serde_repr!(PyDcfSensitivityPair, "DcfSensitivityPair");

#[pymethods]
impl PyDcfSensitivityPair {
    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "DcfSensitivityPair.parameter_id")]
    fn parameter_id(&self) -> &str {
        &self.inner.parameter_id
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "DcfSensitivityPair.low")]
    fn low(&self) -> PyDcfSensitivityEndpoint {
        PyDcfSensitivityEndpoint {
            inner: self.inner.low.clone(),
        }
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "DcfSensitivityPair.high")]
    fn high(&self) -> PyDcfSensitivityEndpoint {
        PyDcfSensitivityEndpoint {
            inner: self.inner.high.clone(),
        }
    }
}

wire_methods!(
    PyDcfSensitivityPair,
    DcfSensitivityPair,
    "DcfSensitivityPair",
    module = "finstack_quant.statements_analytics._valuation.sensitivity"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "DcfShockReport")]
#[pyclass(
    name = "DcfShockReport",
    module = "finstack_quant.statements_analytics",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub(super) struct PyDcfShockReport {
    inner: DcfShockReport,
}

crate::bindings::macros::serde_repr!(PyDcfShockReport, "DcfShockReport");

#[pymethods]
impl PyDcfShockReport {
    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "DcfShockReport.baseline_enterprise_value")]
    fn baseline_enterprise_value(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.baseline_enterprise_value)
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.sensitivity", "DcfShockReport.pairs")]
    fn pairs(&self) -> Vec<PyDcfSensitivityPair> {
        self.inner
            .pairs
            .iter()
            .cloned()
            .map(|inner| PyDcfSensitivityPair { inner })
            .collect()
    }
}

wire_methods!(
    PyDcfShockReport,
    DcfShockReport,
    "DcfShockReport",
    module = "finstack_quant.statements_analytics._valuation.sensitivity"
);

impl PyDcfShockReport {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table())
    }
}

tabular_methods!(
    PyDcfShockReport,
    "DcfShockReport",
    module = "finstack_quant.statements_analytics._valuation.sensitivity"
);
