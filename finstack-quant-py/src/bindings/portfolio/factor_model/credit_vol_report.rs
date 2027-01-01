use pyo3::prelude::*;
use pyo3::types::PyDict;

use finstack_quant_portfolio::factor_model::{
    self as fm, CreditVolReport, LevelVolContribution, PositionVolContribution,
};

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{
    py_getters, py_py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::models::factor::credit::PyCreditFactorModel;
use crate::errors::{core_to_py, portfolio_to_py};

use crate::bindings::models::factor::risk::PyRiskDecomposition;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.credit_vol_report", "LevelVolContribution")]
#[pyclass(
    name = "LevelVolContribution",
    module = "finstack_quant.portfolio",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(super) struct PyLevelVolContribution {
    pub(crate) inner: LevelVolContribution,
}

impl PyLevelVolContribution {
    fn from_inner(inner: LevelVolContribution) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyLevelVolContribution,
    LevelVolContribution,
    "LevelVolContribution",
    module = "finstack_quant.portfolio._factor_model.credit_vol_report"
);
py_getters!(PyLevelVolContribution("LevelVolContribution", module = "finstack_quant.portfolio._factor_model.credit_vol_report") |s| {
    level_name -> String = s.inner.level_name.clone();
    total -> f64 = s.inner.total;
});
py_py_getters!(PyLevelVolContribution("LevelVolContribution", module = "finstack_quant.portfolio._factor_model.credit_vol_report") |s, py, 'py| {
    by_bucket -> PyResult<Bound<'py, PyDict>> = {
        let d = PyDict::new(py);
        for (k, v) in &s.inner.by_bucket {
            d.set_item(k, v)?;
        }
        Ok(d)
    };
});
serde_repr!(PyLevelVolContribution, "LevelVolContribution");

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.credit_vol_report", "PositionVolContribution")]
#[pyclass(
    name = "PositionVolContribution",
    module = "finstack_quant.portfolio",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(super) struct PyPositionVolContribution {
    pub(crate) inner: PositionVolContribution,
}

impl PyPositionVolContribution {
    fn from_inner(inner: PositionVolContribution) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyPositionVolContribution,
    PositionVolContribution,
    "PositionVolContribution",
    module = "finstack_quant.portfolio._factor_model.credit_vol_report"
);
py_getters!(PyPositionVolContribution("PositionVolContribution", module = "finstack_quant.portfolio._factor_model.credit_vol_report") |s| {
    position_id -> String = s.inner.position_id.as_str().to_owned();
    factor_total -> f64 = s.inner.factor_total;
    idiosyncratic -> f64 = s.inner.idiosyncratic;
    total -> f64 = s.inner.total;
});
serde_repr!(PyPositionVolContribution, "PositionVolContribution");

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.credit_vol_report", "CreditVolReport")]
#[pyclass(
    name = "CreditVolReport",
    module = "finstack_quant.portfolio",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(super) struct PyCreditVolReport {
    pub(crate) inner: CreditVolReport,
}

wire_methods!(
    PyCreditVolReport,
    CreditVolReport,
    "CreditVolReport",
    module = "finstack_quant.portfolio._factor_model.credit_vol_report"
);
py_getters!(PyCreditVolReport("CreditVolReport", module = "finstack_quant.portfolio._factor_model.credit_vol_report") |s| {
    total -> f64 = s.inner.total;
    horizon_years -> f64 = s.inner.horizon_years;
    reporting_currency -> String = s.inner.reporting_currency.code().to_owned();
    generic -> f64 = s.inner.generic;
    idiosyncratic_total -> f64 = s.inner.idiosyncratic_total;
    by_level -> Vec<PyLevelVolContribution> = s
        .inner
        .by_level
        .iter()
        .cloned()
        .map(PyLevelVolContribution::from_inner)
        .collect();
    by_position -> Option<Vec<PyPositionVolContribution>> = s.inner.by_position.as_ref().map(|rows| {
        rows.iter()
            .cloned()
            .map(PyPositionVolContribution::from_inner)
            .collect()
    });
});
serde_getters!(
    PyCreditVolReport(
        "CreditVolReport",
        module = "finstack_quant.portfolio._factor_model.credit_vol_report"
    ) | s
        | {
            measure = &s.inner.measure;
        }
);
serde_repr!(PyCreditVolReport, "CreditVolReport");

impl PyCreditVolReport {
    fn from_inner(inner: CreditVolReport) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyCreditVolReport {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.credit_vol_report", "CreditVolReport.to_level_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_level_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_level_table().map_err(core_to_py)?)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.credit_vol_report", "CreditVolReport.to_position_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_position_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_position_table().map_err(core_to_py)?)
    }
}

impl PyCreditVolReport {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        self.to_level_table()
    }
}

tabular_methods!(
    PyCreditVolReport,
    "CreditVolReport",
    module = "finstack_quant.portfolio._factor_model.credit_vol_report"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.credit_vol_report", "build_credit_vol_report")]
#[pyfunction]
#[pyo3(signature = (decomposition, model, by_position))]
pub(super) fn build_credit_vol_report(
    py: Python<'_>,
    decomposition: &PyRiskDecomposition,
    model: &PyCreditFactorModel,
    by_position: bool,
) -> PyResult<PyCreditVolReport> {
    let decomposition = &decomposition.inner;
    let model = &model.inner;
    py.detach(|| fm::build_credit_vol_report(decomposition, model, by_position))
        .map(PyCreditVolReport::from_inner)
        .map_err(portfolio_to_py)
}
