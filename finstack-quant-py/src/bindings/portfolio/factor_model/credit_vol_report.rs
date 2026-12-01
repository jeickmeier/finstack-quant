use pyo3::prelude::*;
use pyo3::types::PyDict;

use finstack_quant_portfolio::factor_model::{
    self as fm, CreditVolReport, LevelVolContribution, PositionVolContribution,
};

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::tabular_methods;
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

#[pymethods]
impl PyLevelVolContribution {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.credit_vol_report", "LevelVolContribution.by_bucket")]
    #[getter]
    fn by_bucket<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let d = PyDict::new(py);
        for (k, v) in &self.inner.by_bucket {
            d.set_item(k, v)?;
        }
        Ok(d)
    }

    fn __repr__(&self) -> String {
        format!(
            "LevelVolContribution(level_name={:?}, total={}, buckets={})",
            self.inner.level_name,
            self.inner.total,
            self.inner.by_bucket.len(),
        )
    }
}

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

#[pymethods]
impl PyPositionVolContribution {
    fn __repr__(&self) -> String {
        format!(
            "PositionVolContribution(position_id={:?}, factor_total={}, idiosyncratic={}, total={})",
            self.inner.position_id.as_str(),
            self.inner.factor_total,
            self.inner.idiosyncratic,
            self.inner.total,
        )
    }
}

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

crate::bindings::macros::wire_methods!(
    PyCreditVolReport,
    CreditVolReport,
    "CreditVolReport",
    module = "finstack_quant.portfolio._factor_model.credit_vol_report"
);

impl PyCreditVolReport {
    fn from_inner(inner: CreditVolReport) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyCreditVolReport {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.credit_vol_report", "CreditVolReport.measure")]
    #[getter]
    fn measure<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.measure)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.credit_vol_report", "CreditVolReport.by_level")]
    #[getter]
    fn by_level(&self) -> Vec<PyLevelVolContribution> {
        self.inner
            .by_level
            .iter()
            .cloned()
            .map(PyLevelVolContribution::from_inner)
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.credit_vol_report", "CreditVolReport.by_position")]
    #[getter]
    fn by_position(&self) -> Option<Vec<PyPositionVolContribution>> {
        self.inner.by_position.as_ref().map(|rows| {
            rows.iter()
                .cloned()
                .map(PyPositionVolContribution::from_inner)
                .collect()
        })
    }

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

    fn __repr__(&self) -> String {
        format!(
            "CreditVolReport(total={}, generic={}, idiosyncratic_total={}, by_level={})",
            self.inner.total,
            self.inner.generic,
            self.inner.idiosyncratic_total,
            self.inner.by_level.len(),
        )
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

crate::bindings::macros::wire_methods!(
    PyLevelVolContribution,
    LevelVolContribution,
    "LevelVolContribution",
    module = "finstack_quant.portfolio._factor_model.credit_vol_report"
);

crate::bindings::macros::wire_methods!(
    PyPositionVolContribution,
    PositionVolContribution,
    "PositionVolContribution",
    module = "finstack_quant.portfolio._factor_model.credit_vol_report"
);

crate::bindings::macros::py_getters!(PyLevelVolContribution |item| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.credit_vol_report", "LevelVolContribution.level_name")]
    level_name -> String = item.inner.level_name.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.credit_vol_report", "LevelVolContribution.total")]
    total -> f64 = item.inner.total;
});

crate::bindings::macros::py_getters!(PyPositionVolContribution |item| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.credit_vol_report", "PositionVolContribution.position_id")]
    position_id -> String = item.inner.position_id.as_str().to_owned();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.credit_vol_report", "PositionVolContribution.factor_total")]
    factor_total -> f64 = item.inner.factor_total;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.credit_vol_report", "PositionVolContribution.idiosyncratic")]
    idiosyncratic -> f64 = item.inner.idiosyncratic;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.credit_vol_report", "PositionVolContribution.total")]
    total -> f64 = item.inner.total;
});

crate::bindings::macros::py_getters!(PyCreditVolReport |item| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.credit_vol_report", "CreditVolReport.total")]
    total -> f64 = item.inner.total;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.credit_vol_report", "CreditVolReport.generic")]
    generic -> f64 = item.inner.generic;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._factor_model.credit_vol_report", "CreditVolReport.idiosyncratic_total")]
    idiosyncratic_total -> f64 = item.inner.idiosyncratic_total;
});
