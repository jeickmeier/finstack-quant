//! Merton structural credit model and report Python bindings.

use super::paths::PySimulatedPaths;
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::core::market_data::curves::PyHazardCurve;
use crate::bindings::core::table::PyLabeledSeries;
use crate::bindings::date_utils::py_to_date;
use crate::bindings::macros::{py_getters, tabular_methods, wire_methods};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_models::credit::{
    AssetDynamics, MertonBarrierType, MertonModel, MertonReport, MertonReportRequest,
    merton_report as rust_merton_report,
};
use pyo3::prelude::*;
use std::sync::Arc;

#[doc = pydoc!("finstack_quant.models.credit._merton", "MertonBarrierType")]
#[pyclass(
    name = "MertonBarrierType",
    module = "finstack_quant.models.credit",
    frozen,
    eq
)]
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct PyBarrierType {
    pub(crate) inner: MertonBarrierType,
}

impl PyBarrierType {
    pub(crate) fn from_inner(inner: MertonBarrierType) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyBarrierType {
    #[doc = pydoc!("finstack_quant.models.credit._merton", "MertonBarrierType.terminal")]
    #[staticmethod]
    fn terminal() -> Self {
        Self {
            inner: MertonBarrierType::Terminal,
        }
    }

    #[doc = pydoc!("finstack_quant.models.credit._merton", "MertonBarrierType.first_passage")]
    #[staticmethod]
    fn first_passage(barrier_growth_rate: f64) -> Self {
        Self {
            inner: MertonBarrierType::FirstPassage {
                barrier_growth_rate,
            },
        }
    }
}

crate::bindings::macros::serde_repr!(PyBarrierType, "MertonBarrierType", variant);

wire_methods!(
    PyBarrierType,
    MertonBarrierType,
    "MertonBarrierType",
    module = "finstack_quant.models.credit._merton"
);

#[doc = pydoc!("finstack_quant.models.credit._merton", "AssetDynamics")]
#[pyclass(
    name = "AssetDynamics",
    module = "finstack_quant.models.credit",
    frozen,
    eq
)]
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct PyAssetDynamics {
    pub(crate) inner: AssetDynamics,
}

impl PyAssetDynamics {
    pub(crate) fn from_inner(inner: AssetDynamics) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyAssetDynamics {
    #[doc = pydoc!("finstack_quant.models.credit._merton", "AssetDynamics.geometric_brownian")]
    #[staticmethod]
    fn geometric_brownian() -> Self {
        Self {
            inner: AssetDynamics::GeometricBrownian,
        }
    }

    #[doc = pydoc!("finstack_quant.models.credit._merton", "AssetDynamics.jump_diffusion")]
    #[staticmethod]
    fn jump_diffusion(
        jump_intensity: f64,
        jump_mean: f64,
        jump_vol: f64,
        omitted_mass_budget: f64,
        max_terms: usize,
    ) -> Self {
        Self {
            inner: AssetDynamics::JumpDiffusion {
                jump_intensity,
                jump_mean,
                jump_vol,
                omitted_mass_budget,
                max_terms,
            },
        }
    }

    #[doc = pydoc!("finstack_quant.models.credit._merton", "AssetDynamics.credit_grades")]
    #[staticmethod]
    fn credit_grades(barrier_uncertainty: f64, mean_recovery: f64) -> Self {
        Self {
            inner: AssetDynamics::CreditGrades {
                barrier_uncertainty,
                mean_recovery,
            },
        }
    }
}

crate::bindings::macros::serde_repr!(PyAssetDynamics, "AssetDynamics", variant);

wire_methods!(
    PyAssetDynamics,
    AssetDynamics,
    "AssetDynamics",
    module = "finstack_quant.models.credit._merton"
);

#[doc = pydoc!("finstack_quant.models.credit._merton", "MertonModel")]
#[pyclass(
    name = "MertonModel",
    module = "finstack_quant.models.credit",
    frozen,
    eq
)]
#[derive(Clone, PartialEq)]
pub(crate) struct PyMertonModel {
    pub(crate) inner: MertonModel,
}

#[pymethods]
impl PyMertonModel {
    #[doc = pydoc!("finstack_quant.models.credit._merton", "MertonModel.__init__")]
    #[new]
    #[pyo3(signature = (asset_value, asset_vol, debt_barrier, risk_free_rate, payout_rate, barrier_type, dynamics))]
    fn new(
        asset_value: f64,
        asset_vol: f64,
        debt_barrier: f64,
        risk_free_rate: f64,
        payout_rate: f64,
        barrier_type: PyRef<'_, PyBarrierType>,
        dynamics: PyRef<'_, PyAssetDynamics>,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: MertonModel::new(
                asset_value,
                asset_vol,
                debt_barrier,
                risk_free_rate,
                payout_rate,
                barrier_type.inner,
                dynamics.inner,
            )
            .map_err(core_to_py)?,
        })
    }

    #[doc = pydoc!("finstack_quant.models.credit._merton", "MertonModel.from_equity")]
    #[staticmethod]
    fn from_equity(
        equity_value: f64,
        equity_vol: f64,
        total_debt: f64,
        risk_free_rate: f64,
        payout_rate: f64,
        maturity: f64,
        controls: &Bound<'_, PyAny>,
    ) -> PyResult<(Self, Py<PyAny>)> {
        let py = controls.py();
        let controls = crate::bindings::json_bridge::py_to_serde(py, controls, "controls")?;
        let (inner, diagnostics) = py
            .detach(|| {
                MertonModel::from_equity(
                    equity_value,
                    equity_vol,
                    total_debt,
                    risk_free_rate,
                    payout_rate,
                    maturity,
                    controls,
                )
            })
            .map_err(core_to_py)?;
        Ok((
            Self { inner },
            crate::bindings::json_bridge::serde_to_py(py, &diagnostics)?.unbind(),
        ))
    }

    #[doc = pydoc!("finstack_quant.models.credit._merton", "MertonModel.from_cds_proxy_spread")]
    #[staticmethod]
    fn from_cds_proxy_spread(fit: &Bound<'_, PyAny>) -> PyResult<(Self, f64)> {
        let py = fit.py();
        let fit = crate::bindings::json_bridge::py_to_serde(py, fit, "CdsProxyFit")?;
        let (inner, residual) = py
            .detach(|| MertonModel::from_cds_proxy_spread(fit))
            .map_err(core_to_py)?;
        Ok((Self { inner }, residual))
    }

    #[doc = pydoc!("finstack_quant.models.credit._merton", "MertonModel.from_target_pd")]
    #[staticmethod]
    fn from_target_pd(
        asset_value: f64,
        asset_vol: f64,
        risk_free_rate: f64,
        payout_rate: f64,
        target_pd: f64,
        maturity: f64,
        controls: &Bound<'_, PyAny>,
    ) -> PyResult<(Self, Py<PyAny>)> {
        let py = controls.py();
        let controls = crate::bindings::json_bridge::py_to_serde(py, controls, "controls")?;
        let (inner, diagnostics) = py
            .detach(|| {
                MertonModel::from_target_pd(
                    asset_value,
                    asset_vol,
                    risk_free_rate,
                    payout_rate,
                    target_pd,
                    maturity,
                    controls,
                )
            })
            .map_err(core_to_py)?;
        Ok((
            Self { inner },
            crate::bindings::json_bridge::serde_to_py(py, &diagnostics)?.unbind(),
        ))
    }

    #[doc = pydoc!("finstack_quant.models.credit._merton", "MertonModel.kmv_default_point")]
    #[staticmethod]
    fn kmv_default_point(short_term_debt: f64, long_term_debt: f64) -> PyResult<f64> {
        MertonModel::kmv_default_point(short_term_debt, long_term_debt).map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.credit._merton", "MertonModel.credit_grades")]
    #[staticmethod]
    fn credit_grades(
        py: Python<'_>,
        equity_value: f64,
        equity_vol: f64,
        total_debt: f64,
        risk_free_rate: f64,
        barrier_uncertainty: f64,
        mean_recovery: f64,
    ) -> PyResult<Self> {
        let inner = py
            .detach(|| {
                MertonModel::credit_grades(
                    equity_value,
                    equity_vol,
                    total_debt,
                    risk_free_rate,
                    barrier_uncertainty,
                    mean_recovery,
                )
            })
            .map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = pydoc!("finstack_quant.models.credit._merton", "MertonModel.jump_truncation")]
    fn jump_truncation(&self, horizon: f64) -> PyResult<Option<(usize, f64)>> {
        self.inner.jump_truncation(horizon).map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.credit._merton", "MertonModel.distance_to_default")]
    fn distance_to_default(&self, horizon: f64) -> PyResult<f64> {
        self.inner.distance_to_default(horizon).map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.credit._merton", "MertonModel.distance_to_default_with_drift")]
    fn distance_to_default_with_drift(&self, asset_drift: f64, horizon: f64) -> PyResult<f64> {
        self.inner
            .distance_to_default_with_drift(asset_drift, horizon)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.credit._merton", "MertonModel.default_probability")]
    fn default_probability(&self, horizon: f64) -> PyResult<f64> {
        self.inner.default_probability(horizon).map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.credit._merton", "MertonModel.default_probabilities")]
    #[pyo3(text_signature = "($self, horizons)")]
    fn default_probabilities(&self, horizons: Vec<f64>) -> PyResult<PyLabeledSeries> {
        let labels: Vec<String> = horizons.iter().map(|h| h.to_string()).collect();
        let values = self
            .inner
            .default_probabilities(&horizons)
            .map_err(core_to_py)?;
        Ok(
            PyLabeledSeries::from_f64("default_probability", labels, values)?
                .with_index_name("horizon"),
        )
    }

    #[doc = pydoc!("finstack_quant.models.credit._merton", "MertonModel.default_probability_with_drift")]
    fn default_probability_with_drift(&self, asset_drift: f64, horizon: f64) -> PyResult<f64> {
        self.inner
            .default_probability_with_drift(asset_drift, horizon)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.credit._merton", "MertonModel.implied_spread")]
    fn implied_spread(&self, horizon: f64, recovery: f64) -> PyResult<f64> {
        self.inner
            .implied_spread(horizon, recovery)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.credit._merton", "MertonModel.debt_spread")]
    fn debt_spread(&self, horizon: f64) -> PyResult<f64> {
        self.inner.debt_spread(horizon).map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.credit._merton", "MertonModel.cds_proxy_spread")]
    fn cds_proxy_spread(
        &self,
        maturity: f64,
        recovery: f64,
        intervals: usize,
        survival_basis: &Bound<'_, PyAny>,
    ) -> PyResult<f64> {
        let py = survival_basis.py();
        let basis = crate::bindings::json_bridge::py_to_serde(py, survival_basis, "SurvivalBasis")?;
        py.detach(|| {
            self.inner
                .cds_proxy_spread(maturity, recovery, intervals, basis)
        })
        .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.credit._merton", "MertonModel.implied_equity")]
    fn implied_equity(&self, horizon: f64) -> PyResult<(f64, f64)> {
        self.inner.implied_equity(horizon).map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.credit._merton", "MertonModel.to_hazard_curve")]
    #[pyo3(text_signature = "($self, id, base_date, tenors, recovery, day_count, terms)")]
    fn to_hazard_curve(
        &self,
        id: &str,
        base_date: &Bound<'_, PyAny>,
        tenors: Vec<f64>,
        recovery: f64,
        day_count: &Bound<'_, PyAny>,
        terms: &Bound<'_, PyAny>,
    ) -> PyResult<(PyHazardCurve, f64)> {
        let terms =
            crate::bindings::json_bridge::py_to_serde(terms.py(), terms, "MertonHazardTerms")?;
        let base_date = py_to_date(base_date)?;
        let day_count = extract_day_count(day_count)?;
        let (curve, origin) = self
            .inner
            .to_hazard_curve(id, base_date, &tenors, recovery, day_count, terms)
            .map_err(core_to_py)?;
        Ok((PyHazardCurve::from_inner(Arc::new(curve)), origin))
    }

    #[doc = pydoc!("finstack_quant.models.credit._merton", "MertonModel.simulate_paths")]
    #[pyo3(text_signature = "($self, num_paths, num_steps, horizon, seed, stream, antithetic)")]
    fn simulate_paths(
        &self,
        num_paths: usize,
        num_steps: usize,
        horizon: f64,
        seed: u64,
        stream: u64,
        antithetic: bool,
    ) -> PyResult<PySimulatedPaths> {
        let paths = Python::attach(|py| {
            py.detach(|| {
                self.inner
                    .simulate_paths(num_paths, num_steps, horizon, seed, stream, antithetic)
            })
        })
        .map_err(core_to_py)?;
        Ok(PySimulatedPaths::from_inner(paths))
    }
}

crate::bindings::macros::serde_repr!(PyMertonModel, "MertonModel");

py_getters!(PyMertonModel("MertonModel", module = "finstack_quant.models.credit._merton") |s| {
    asset_value -> f64 = s.inner.asset_value();
    asset_vol -> f64 = s.inner.asset_vol();
    debt_barrier -> f64 = s.inner.debt_barrier();
    risk_free_rate -> f64 = s.inner.risk_free_rate();
    payout_rate -> f64 = s.inner.payout_rate();
    barrier_type -> PyBarrierType = PyBarrierType::from_inner(*s.inner.barrier_type());
    dynamics -> PyAssetDynamics = PyAssetDynamics::from_inner(*s.inner.dynamics());
});

tabular_methods!(
    PyMertonModel,
    "MertonModel",
    module = "finstack_quant.models.credit._merton",
    table = to_table
);
wire_methods!(
    PyMertonModel,
    MertonModel,
    "MertonModel",
    module = "finstack_quant.models.credit._merton"
);

#[doc = pydoc!("finstack_quant.models.credit._merton", "MertonReport")]
#[pyclass(name = "MertonReport", module = "finstack_quant.models.credit", frozen)]
#[derive(Clone)]
pub(crate) struct PyMertonReport {
    pub(crate) inner: MertonReport,
}

crate::bindings::macros::serde_repr!(PyMertonReport, "MertonReport");

#[pymethods]
impl PyMertonReport {
    #[doc = pydoc!("finstack_quant.models.credit._merton", "MertonReport.errors")]
    #[getter]
    fn errors(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        Ok(crate::bindings::json_bridge::serde_to_py(py, &self.inner.errors)?.unbind())
    }

    #[doc = pydoc!("finstack_quant.models.credit._merton", "MertonReport.equity_diagnostics")]
    #[getter]
    fn equity_diagnostics(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        Ok(crate::bindings::json_bridge::serde_to_py(py, &self.inner.equity_diagnostics)?.unbind())
    }
}

py_getters!(PyMertonReport("MertonReport", module = "finstack_quant.models.credit._merton") |s| {
    model -> PyMertonModel = PyMertonModel {
        inner: s.inner.model.clone(),
    };
    default_point -> Option<f64> = s.inner.default_point;
    horizons -> Vec<f64> = s.inner.horizons.clone();
    default_probabilities -> Vec<f64> = s.inner.default_probabilities.clone();
    distance_to_default -> Option<Vec<f64>> = s.inner.distance_to_default.clone();
    implied_spread -> Option<Vec<f64>> = s.inner.implied_spread.clone();
    debt_spread -> Option<Vec<f64>> = s.inner.debt_spread.clone();
    maturity -> f64 = s.inner.maturity;
    recovery -> f64 = s.inner.recovery;
    origin_pd -> f64 = s.inner.origin_pd;
    cds_intervals -> usize = s.inner.cds_intervals;
    survival_basis -> &'static str = s.inner.survival_basis.as_str();
    cds_proxy_spread -> Option<f64> = s.inner.cds_proxy_spread;
    implied_equity -> Option<(f64, f64)> = s
        .inner
        .implied_equity
        .map(|equity| (equity.value, equity.vol));
    jump_truncation -> Option<Vec<(usize,f64)>> = s.inner.jump_truncation.clone();
    probability_basis -> &'static str = s.inner.probability_basis.as_str();
});

tabular_methods!(
    PyMertonReport,
    "MertonReport",
    module = "finstack_quant.models.credit._merton",
    table = to_table
);
wire_methods!(
    PyMertonReport,
    MertonReport,
    "MertonReport",
    module = "finstack_quant.models.credit._merton"
);

#[doc = pydoc!("finstack_quant.models.credit._merton", "merton_report")]
#[pyfunction]
#[pyo3(text_signature = "(request)")]
pub(super) fn merton_report(request: &Bound<'_, PyAny>) -> PyResult<PyMertonReport> {
    let py = request.py();
    let request: MertonReportRequest =
        crate::bindings::json_bridge::py_to_serde(py, request, "MertonReportRequest")?;
    let inner = py
        .detach(|| rust_merton_report(&request))
        .map_err(core_to_py)?;
    Ok(PyMertonReport { inner })
}
