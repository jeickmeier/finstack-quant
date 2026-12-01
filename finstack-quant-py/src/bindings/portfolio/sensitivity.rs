//! Python bindings for the factor-model sensitivity engines.
//!
//! Wraps `finstack_quant_portfolio::sensitivity` to expose delta-based and
//! full-repricing factor sensitivities from Python, with Arrow table export.

use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::extract::extract_records;
use crate::bindings::macros::tabular_methods;
use crate::bindings::portfolio::container::PyPortfolio;
use crate::bindings::table_builders::TableBuilder;
use crate::errors::{core_to_py, display_to_py};
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._sensitivity", "SensitivityMatrix")]
#[pyclass(
    name = "SensitivityMatrix",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub(crate) struct PySensitivityMatrix {
    base_currency: finstack_quant_core::currency::Currency,
    pub(crate) inner: finstack_quant_factor::SensitivityMatrix,
}

impl PySensitivityMatrix {
    pub(crate) fn from_inner(
        inner: finstack_quant_factor::SensitivityMatrix,
        base_currency: finstack_quant_core::currency::Currency,
    ) -> Self {
        Self {
            inner,
            base_currency,
        }
    }
}

#[pymethods]
impl PySensitivityMatrix {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._sensitivity", "SensitivityMatrix.base_currency")]
    #[getter]
    fn base_currency(&self) -> String {
        self.base_currency.to_string()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._sensitivity", "SensitivityMatrix.position_ids")]
    #[getter]
    fn position_ids(&self) -> Vec<String> {
        self.inner.position_ids().to_vec()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._sensitivity", "SensitivityMatrix.factor_ids")]
    #[getter]
    fn factor_ids(&self) -> Vec<String> {
        self.inner
            .factor_ids()
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._sensitivity", "SensitivityMatrix.n_positions")]
    #[getter]
    fn n_positions(&self) -> usize {
        self.inner.n_positions()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._sensitivity", "SensitivityMatrix.n_factors")]
    #[getter]
    fn n_factors(&self) -> usize {
        self.inner.n_factors()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._sensitivity", "SensitivityMatrix.delta")]
    #[pyo3(text_signature = "($self, position_idx, factor_idx)")]
    fn delta(
        &self,
        position_idx: &Bound<'_, PyAny>,
        factor_idx: &Bound<'_, PyAny>,
    ) -> PyResult<f64> {
        let position_idx = if let Ok(id) = position_idx.extract::<String>() {
            self.inner
                .position_ids()
                .iter()
                .position(|position| *position == id)
                .ok_or_else(|| crate::errors::key_error(id))?
        } else {
            position_idx.extract::<usize>()?
        };
        let factor_idx = if let Ok(id) = factor_idx.extract::<String>() {
            self.inner
                .factor_ids()
                .iter()
                .position(|factor| factor.as_str() == id)
                .ok_or_else(|| crate::errors::key_error(id))?
        } else {
            factor_idx.extract::<usize>()?
        };
        self.inner
            .delta(position_idx, factor_idx)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._sensitivity", "SensitivityMatrix.position_deltas")]
    #[pyo3(text_signature = "($self, position_idx)")]
    fn position_deltas(&self, position_idx: usize) -> PyResult<Vec<f64>> {
        self.inner
            .position_deltas(position_idx)
            .map(<[f64]>::to_vec)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._sensitivity", "SensitivityMatrix.factor_deltas")]
    #[pyo3(text_signature = "($self, factor_idx)")]
    fn factor_deltas(&self, factor_idx: usize) -> PyResult<Vec<f64>> {
        self.inner.factor_deltas(factor_idx).map_err(core_to_py)
    }

    fn __repr__(&self) -> String {
        format!(
            "SensitivityMatrix(positions={}, factors={})",
            self.inner.n_positions(),
            self.inner.n_factors()
        )
    }
}

impl PySensitivityMatrix {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let position_ids: Vec<String> = self
            .inner
            .position_ids()
            .iter()
            .map(ToString::to_string)
            .collect();
        let mut builder = TableBuilder::new().utf8("position_id", position_ids)?;
        for (fi, factor_id) in self.inner.factor_ids().iter().enumerate() {
            let col = self.inner.factor_deltas(fi).map_err(core_to_py)?.to_vec();
            builder = builder.f64(factor_id.as_str(), col)?;
        }
        builder.build()
    }
}

tabular_methods!(
    PySensitivityMatrix,
    "SensitivityMatrix",
    module = "finstack_quant.portfolio._sensitivity",
    index = "position_id"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._sensitivity", "FactorPnlProfile")]
#[pyclass(
    name = "FactorPnlProfile",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
struct PyFactorPnlProfile {
    inner: finstack_quant_portfolio::sensitivity::FactorPnlProfile,
}

crate::bindings::macros::wire_methods!(
    PyFactorPnlProfile,
    finstack_quant_portfolio::sensitivity::FactorPnlProfile,
    "FactorPnlProfile",
    module = "finstack_quant.portfolio._sensitivity"
);

impl PyFactorPnlProfile {
    fn from_inner(inner: finstack_quant_portfolio::sensitivity::FactorPnlProfile) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyFactorPnlProfile {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._sensitivity", "FactorPnlProfile.base_currency")]
    #[getter]
    fn base_currency(&self) -> String {
        self.inner.base_currency.to_string()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._sensitivity", "FactorPnlProfile.factor_id")]
    #[getter]
    fn factor_id(&self) -> String {
        self.inner.factor_id.to_string()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._sensitivity", "FactorPnlProfile.position_ids")]
    #[getter]
    fn position_ids(&self) -> Vec<String> {
        self.inner.position_ids.clone()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._sensitivity", "FactorPnlProfile.shifts")]
    #[getter]
    fn shifts(&self) -> Vec<f64> {
        self.inner.shifts.clone()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._sensitivity", "FactorPnlProfile.position_pnls")]
    #[getter]
    fn position_pnls(&self) -> Vec<Vec<f64>> {
        self.inner.position_pnls.clone()
    }

    fn __repr__(&self) -> String {
        format!(
            "FactorPnlProfile(factor={:?}, shifts={}, positions={})",
            self.inner.factor_id.as_str(),
            self.inner.shifts.len(),
            self.inner.position_ids.len(),
        )
    }
}

impl PyFactorPnlProfile {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        self.inner.validate().map_err(core_to_py)?;
        let mut builder = TableBuilder::new().f64("shift", self.inner.shifts.clone())?;
        for (pi, pid) in self.inner.position_ids.iter().enumerate() {
            let column: Vec<f64> = self.inner.position_pnls.iter().map(|row| row[pi]).collect();
            builder = builder.f64(pid.as_str(), column)?;
        }
        builder.build()
    }
}

tabular_methods!(
    PyFactorPnlProfile,
    "FactorPnlProfile",
    module = "finstack_quant.portfolio._sensitivity",
    index = "shift"
);

/// Deserialize factor definitions from a list of dicts or
/// ``pandas.DataFrame``.
fn extract_factors(
    py: Python<'_>,
    factors: &Bound<'_, PyAny>,
) -> PyResult<Vec<finstack_quant_factor::FactorDefinition>> {
    if let Ok(typed) = factors.extract::<Vec<PyRef<'_, crate::bindings::models::factor::definitions::PyFactorDefinition>>>() {
        return Ok(typed.into_iter().map(|factor| factor.inner.clone()).collect());
    }
    extract_records(py, factors, "factors")
}

/// Deserialize an optional ``BumpSizeConfig`` from a dict.
fn extract_bump_config(
    py: Python<'_>,
    bump_config: Option<&Bound<'_, PyAny>>,
) -> PyResult<Option<finstack_quant_factor::BumpSizeConfig>> {
    bump_config
        .map(|obj| extract_records(py, obj, "bump_config"))
        .transpose()
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._sensitivity", "compute_factor_sensitivities")]
#[pyfunction]
#[pyo3(signature = (portfolio, factors, market, as_of, bump_config=None))]
fn compute_factor_sensitivities(
    py: Python<'_>,
    portfolio: PyRef<'_, PyPortfolio>,
    factors: &Bound<'_, PyAny>,
    market: PyRef<'_, PyMarketContext>,
    as_of: &Bound<'_, PyAny>,
    bump_config: Option<&Bound<'_, PyAny>>,
) -> PyResult<PySensitivityMatrix> {
    let portfolio = &portfolio.inner;
    let factors = extract_factors(py, factors)?;
    let market = &market.inner;
    let as_of = crate::bindings::date_utils::py_to_date(as_of)?;
    let bump_config = extract_bump_config(py, bump_config)?;
    let base_currency = portfolio.base_currency;
    py.detach(move || {
        finstack_quant_portfolio::sensitivity::compute_factor_sensitivities(
            portfolio,
            &factors,
            market,
            as_of,
            bump_config,
        )
    })
    .map(|matrix| PySensitivityMatrix::from_inner(matrix, base_currency))
    .map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._sensitivity", "compute_pnl_profiles")]
#[pyfunction]
#[pyo3(signature = (portfolio, factors, market, as_of, bump_config=None, n_points=None))]
fn compute_pnl_profiles(
    py: Python<'_>,
    portfolio: PyRef<'_, PyPortfolio>,
    factors: &Bound<'_, PyAny>,
    market: PyRef<'_, PyMarketContext>,
    as_of: &Bound<'_, PyAny>,
    bump_config: Option<&Bound<'_, PyAny>>,
    n_points: Option<usize>,
) -> PyResult<Vec<PyFactorPnlProfile>> {
    let portfolio = &portfolio.inner;
    let factors = extract_factors(py, factors)?;
    let market = &market.inner;
    let as_of = crate::bindings::date_utils::py_to_date(as_of)?;
    let bump_config = extract_bump_config(py, bump_config)?;
    py.detach(move || {
        finstack_quant_portfolio::sensitivity::compute_pnl_profiles(
            portfolio,
            &factors,
            market,
            as_of,
            bump_config,
            n_points,
        )
    })
    .map(|profiles| {
        profiles
            .into_iter()
            .map(PyFactorPnlProfile::from_inner)
            .collect()
    })
    .map_err(core_to_py)
}

/// Register factor-model functions on the valuations submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PySensitivityMatrix>()?;
    m.add_class::<PyFactorPnlProfile>()?;
    m.add_function(pyo3::wrap_pyfunction!(compute_factor_sensitivities, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(compute_pnl_profiles, m)?)?;
    Ok(())
}

impl PySensitivityMatrix {
    fn encode_json(&self, py: Python<'_>) -> PyResult<String> {
        py.detach(|| {
            serde_json::to_string(
                &finstack_quant_portfolio::sensitivity::SensitivityMatrixJson::from_matrix(
                    &self.inner,
                    self.base_currency,
                ),
            )
        })
        .map_err(display_to_py)
    }

    fn decode_json(py: Python<'_>, json: &str) -> PyResult<Self> {
        let wire: finstack_quant_portfolio::sensitivity::SensitivityMatrixJson = py
            .detach(|| serde_json::from_str(json))
            .map_err(display_to_py)?;
        let base_currency = wire.base_currency;
        let inner = py
            .detach(|| finstack_quant_factor::SensitivityMatrix::try_from(wire))
            .map_err(core_to_py)?;
        Ok(Self::from_inner(inner, base_currency))
    }
}

crate::bindings::macros::wire_methods!(
    PySensitivityMatrix,
    "SensitivityMatrix",
    module = "finstack_quant.portfolio._sensitivity",
    encode = encode_json,
    decode = decode_json
);
