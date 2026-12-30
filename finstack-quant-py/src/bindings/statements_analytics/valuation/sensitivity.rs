//! DCF valuation results, sensitivity grids, and Monte Carlo distributions.

use super::inputs::{PyCorporateDcfRequest, PyEquityBridge};
use crate::bindings::core::money::PyMoney;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{
    plot_accessor, py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::statements::evaluator::PyStatementResult;
use crate::bindings::statements::types::PyFinancialModelSpec;
use crate::errors::{core_to_py, statements_to_py};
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

serde_repr!(PyDcfSensitivityGridSpec, "DcfSensitivityGridSpec");

py_getters!(PyDcfSensitivityGridSpec("DcfSensitivityGridSpec", module = "finstack_quant.statements_analytics._valuation.sensitivity") |s| {
    wacc_values -> Vec<f64> = s.inner.wacc_values.clone();
    terminal_values -> Vec<f64> = s.inner.terminal_values.clone();
});
wire_methods!(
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

serde_repr!(PyDcfSensitivityGridResult, "DcfSensitivityGridResult");
plot_accessor!(
    PyDcfSensitivityGridResult,
    "DcfSensitivityGridResult",
    module = "finstack_quant.statements_analytics._valuation.sensitivity"
);

wire_methods!(
    PyDcfSensitivityGridResult,
    DcfSensitivityGridResult,
    "DcfSensitivityGridResult",
    module = "finstack_quant.statements_analytics._valuation.sensitivity"
);

py_getters!(PyDcfSensitivityGridResult("DcfSensitivityGridResult", module = "finstack_quant.statements_analytics._valuation.sensitivity") |s| {
    baseline_enterprise_value -> PyMoney = PyMoney::from_inner(s.inner.baseline_enterprise_value);
    axes -> PyDcfSensitivityGridSpec = PyDcfSensitivityGridSpec {
        inner: s.inner.axes.clone(),
    };
    cells -> Vec<Vec<PyDcfSensitivityEndpoint>> = s
        .inner
        .cells
        .iter()
        .map(|row| {
            row.iter()
                .cloned()
                .map(|inner| PyDcfSensitivityEndpoint { inner })
                .collect()
        })
        .collect();
});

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
    index = "wacc"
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
    let shocks = crate::bindings::json_bridge::py_to_serde(py, shocks, "DCF shocks")?;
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
plot_accessor!(
    PyDcfDistributionResult,
    "DcfDistributionResult",
    module = "finstack_quant.statements_analytics._valuation.sensitivity"
);

crate::bindings::macros::wire_methods!(
    PyDcfDistributionResult,
    DcfDistributionResult,
    "DcfDistributionResult",
    module = "finstack_quant.statements_analytics._valuation.sensitivity"
);

serde_getters!(
    PyDcfDistributionResult(
        "DcfDistributionResult",
        module = "finstack_quant.statements_analytics._valuation.sensitivity"
    ) | s
        | {
            provenance = &s.inner.provenance;
            paths = &s.inner.paths;
            quantiles = &s.inner.quantiles;
        }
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
    from_py_object,
    frozen
)]
#[derive(Clone)]
pub struct PyCorporateValuationResult {
    pub(crate) inner: CorporateValuationResult,
}

serde_repr!(
    PyCorporateValuationResult,
    "CorporateValuationResult",
    field_order
);

py_getters!(PyCorporateValuationResult("CorporateValuationResult", module = "finstack_quant.statements_analytics._valuation.sensitivity") |s| {
    equity_value -> PyMoney = PyMoney::from_inner(s.inner.equity_value);
    enterprise_value -> PyMoney = PyMoney::from_inner(s.inner.enterprise_value);
    net_debt -> PyMoney = PyMoney::from_inner(s.inner.net_debt);
    other_equity_claims -> PyMoney = PyMoney::from_inner(s.inner.other_equity_claims);
    valuation_discount -> PyMoney = PyMoney::from_inner(s.inner.valuation_discount);
    terminal_value_pv -> PyMoney = PyMoney::from_inner(s.inner.terminal_value_pv);
    equity_value_per_share -> Option<f64> = s.inner.equity_value_per_share;
    diluted_shares -> Option<f64> = s.inner.diluted_shares;
    wacc -> Option<f64> = s.inner.wacc;
    pv_explicit -> Option<PyMoney> = s.inner.pv_explicit.map(PyMoney::from_inner);
    terminal_value -> Option<PyMoney> = s.inner.terminal_value.map(PyMoney::from_inner);
    terminal_discount_years -> Option<f64> = s.inner.terminal_discount_years;
    implied_exit_multiple -> Option<f64> = s.inner.implied_exit_multiple;
    equity_bridge -> Option<PyEquityBridge> = s
        .inner
        .equity_bridge
        .clone()
        .map(|inner| PyEquityBridge { inner });
});

serde_getters!(
    PyCorporateValuationResult(
        "CorporateValuationResult",
        module = "finstack_quant.statements_analytics._valuation.sensitivity"
    ) | s
        | {
            periods = &s.inner.periods;
        }
);

plot_accessor!(
    PyCorporateValuationResult,
    "CorporateValuationResult",
    module = "finstack_quant.statements_analytics._valuation.sensitivity"
);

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
    frozen
)]
#[derive(Clone)]
pub(super) struct PyDcfSensitivityEndpoint {
    inner: DcfSensitivityEndpoint,
}

serde_repr!(PyDcfSensitivityEndpoint, "DcfSensitivityEndpoint");

py_getters!(PyDcfSensitivityEndpoint("DcfSensitivityEndpoint", module = "finstack_quant.statements_analytics._valuation.sensitivity") |s| {
    status -> &'static str = match s.inner {
        DcfSensitivityEndpoint::Priced { .. } => "priced",
        DcfSensitivityEndpoint::Unavailable { .. } => "unavailable",
    };
    level -> f64 = match s.inner {
        DcfSensitivityEndpoint::Priced { level, .. }
        | DcfSensitivityEndpoint::Unavailable { level, .. } => level,
    };
    enterprise_value -> Option<PyMoney> = match s.inner {
        DcfSensitivityEndpoint::Priced {
            enterprise_value, ..
        } => Some(PyMoney::from_inner(enterprise_value)),
        DcfSensitivityEndpoint::Unavailable { .. } => None,
    };
    change -> Option<PyMoney> = match s.inner {
        DcfSensitivityEndpoint::Priced { change, .. } => Some(PyMoney::from_inner(change)),
        DcfSensitivityEndpoint::Unavailable { .. } => None,
    };
    reason -> Option<&str> = match &s.inner {
        DcfSensitivityEndpoint::Priced { .. } => None,
        DcfSensitivityEndpoint::Unavailable { reason, .. } => Some(reason),
    };
});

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
    frozen
)]
#[derive(Clone)]
pub(super) struct PyDcfSensitivityPair {
    inner: DcfSensitivityPair,
}

serde_repr!(PyDcfSensitivityPair, "DcfSensitivityPair");

py_getters!(PyDcfSensitivityPair("DcfSensitivityPair", module = "finstack_quant.statements_analytics._valuation.sensitivity") |s| {
    parameter_id -> &str = &s.inner.parameter_id;
    low -> PyDcfSensitivityEndpoint = PyDcfSensitivityEndpoint {
        inner: s.inner.low.clone(),
    };
    high -> PyDcfSensitivityEndpoint = PyDcfSensitivityEndpoint {
        inner: s.inner.high.clone(),
    };
});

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
    frozen
)]
#[derive(Clone)]
pub(super) struct PyDcfShockReport {
    inner: DcfShockReport,
}

serde_repr!(PyDcfShockReport, "DcfShockReport");

py_getters!(PyDcfShockReport("DcfShockReport", module = "finstack_quant.statements_analytics._valuation.sensitivity") |s| {
    baseline_enterprise_value -> PyMoney = PyMoney::from_inner(s.inner.baseline_enterprise_value);
    pairs -> Vec<PyDcfSensitivityPair> = s
        .inner
        .pairs
        .iter()
        .cloned()
        .map(|inner| PyDcfSensitivityPair { inner })
        .collect();
});

plot_accessor!(
    PyDcfShockReport,
    "DcfShockReport",
    module = "finstack_quant.statements_analytics._valuation.sensitivity"
);

wire_methods!(
    PyDcfShockReport,
    DcfShockReport,
    "DcfShockReport",
    module = "finstack_quant.statements_analytics._valuation.sensitivity"
);

impl PyDcfShockReport {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(crate::errors::core_to_py)?)
    }
}

tabular_methods!(
    PyDcfShockReport,
    "DcfShockReport",
    module = "finstack_quant.statements_analytics._valuation.sensitivity"
);
