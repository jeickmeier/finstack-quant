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
use crate::bindings::table_builders::TableBuilder;
use crate::errors::portfolio_to_py;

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
        let rows = &self.inner.by_level;
        let level_names: Vec<String> = rows.iter().map(|l| l.level_name.clone()).collect();
        let totals: Vec<f64> = rows.iter().map(|l| l.total).collect();
        TableBuilder::new()
            .utf8("level_name", level_names)?
            .f64("total", totals)?
            .build()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.credit_vol_report", "CreditVolReport.to_position_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_position_table(&self) -> PyResult<PyArrowTable> {
        let rows: &[PositionVolContribution] =
            self.inner.by_position.as_deref().unwrap_or_default();
        let position_ids: Vec<String> = rows
            .iter()
            .map(|p| p.position_id.as_str().to_owned())
            .collect();
        let factor_totals: Vec<f64> = rows.iter().map(|p| p.factor_total).collect();
        let idiosyncratic: Vec<f64> = rows.iter().map(|p| p.idiosyncratic).collect();
        let totals: Vec<f64> = rows.iter().map(|p| p.total).collect();
        TableBuilder::new()
            .utf8("position_id", position_ids)?
            .f64("factor_total", factor_totals)?
            .f64("idiosyncratic", idiosyncratic)?
            .f64("total", totals)?
            .build()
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
#[pyo3(signature = (decomposition, model, by_position = false))]
pub(super) fn build_credit_vol_report(
    py: Python<'_>,
    decomposition: &PyRiskDecomposition,
    model: &PyCreditFactorModel,
    by_position: bool,
) -> PyResult<PyCreditVolReport> {
    let decomposition = decomposition.inner.clone();
    let model = model.inner.clone();
    py.detach(move || fm::build_credit_vol_report(&decomposition, &model, by_position))
        .map(PyCreditVolReport::from_inner)
        .map_err(portfolio_to_py)
}
