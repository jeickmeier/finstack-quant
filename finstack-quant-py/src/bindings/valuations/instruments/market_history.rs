//! Typed historical-VaR scenario inputs: risk factors, their shifts and dated scenarios.

use crate::bindings::core::currency::extract_currency;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::json_bridge::opt_py_to_serde;
use crate::bindings::macros::{serde_repr, wire_methods};
use crate::bindings::pydoc::pydoc;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations::metrics::risk::{MarketScenario, RiskFactorShift, RiskFactorType};
use pyo3::prelude::*;

#[doc = pydoc!("finstack_quant.valuations.instruments._market_history", "RiskFactorType")]
#[pyclass(
    name = "RiskFactorType",
    module = "finstack_quant.valuations.instruments",
    frozen,
    eq
)]
#[derive(Clone, PartialEq)]
pub(crate) struct PyRiskFactorType {
    pub(crate) inner: RiskFactorType,
}

#[pymethods]
impl PyRiskFactorType {
    #[doc = pydoc!("finstack_quant.valuations.instruments._market_history", "RiskFactorType.discount_rate")]
    #[staticmethod]
    #[pyo3(signature = (curve_id, tenor_years, grid_years))]
    fn discount_rate(curve_id: &str, tenor_years: f64, grid_years: Vec<f64>) -> Self {
        Self {
            inner: RiskFactorType::DiscountRate {
                curve_id: CurveId::new(curve_id),
                tenor_years,
                grid_years,
            },
        }
    }

    #[doc = pydoc!("finstack_quant.valuations.instruments._market_history", "RiskFactorType.forward_rate")]
    #[staticmethod]
    #[pyo3(signature = (curve_id, tenor_years, grid_years))]
    fn forward_rate(curve_id: &str, tenor_years: f64, grid_years: Vec<f64>) -> Self {
        Self {
            inner: RiskFactorType::ForwardRate {
                curve_id: CurveId::new(curve_id),
                tenor_years,
                grid_years,
            },
        }
    }

    #[doc = pydoc!("finstack_quant.valuations.instruments._market_history", "RiskFactorType.credit_spread")]
    #[staticmethod]
    #[pyo3(signature = (curve_id, tenor_years))]
    fn credit_spread(curve_id: &str, tenor_years: f64) -> Self {
        Self {
            inner: RiskFactorType::CreditSpread {
                curve_id: CurveId::new(curve_id),
                tenor_years,
            },
        }
    }

    #[doc = pydoc!("finstack_quant.valuations.instruments._market_history", "RiskFactorType.equity_spot")]
    #[staticmethod]
    #[pyo3(signature = (ticker))]
    fn equity_spot(ticker: String) -> Self {
        Self {
            inner: RiskFactorType::EquitySpot { ticker },
        }
    }

    #[doc = pydoc!("finstack_quant.valuations.instruments._market_history", "RiskFactorType.fx_spot")]
    #[staticmethod]
    #[pyo3(signature = (base, quote))]
    fn fx_spot(base: &Bound<'_, PyAny>, quote: &Bound<'_, PyAny>) -> PyResult<Self> {
        Ok(Self {
            inner: RiskFactorType::FxSpot {
                base: extract_currency(base)?,
                quote: extract_currency(quote)?,
            },
        })
    }

    #[doc = pydoc!("finstack_quant.valuations.instruments._market_history", "RiskFactorType.implied_vol")]
    #[staticmethod]
    #[pyo3(signature = (vol_surface_id, expiry_years, strike))]
    fn implied_vol(vol_surface_id: &str, expiry_years: f64, strike: f64) -> Self {
        Self {
            inner: RiskFactorType::ImpliedVol {
                vol_surface_id: CurveId::new(vol_surface_id),
                expiry_years,
                strike,
            },
        }
    }
}

serde_repr!(PyRiskFactorType, "RiskFactorType");
wire_methods!(
    PyRiskFactorType,
    RiskFactorType,
    "RiskFactorType",
    module = "finstack_quant.valuations.instruments._market_history"
);

#[doc = pydoc!("finstack_quant.valuations.instruments._market_history", "RiskFactorShift")]
#[pyclass(
    name = "RiskFactorShift",
    module = "finstack_quant.valuations.instruments",
    frozen
)]
#[derive(Clone)]
pub(crate) struct PyRiskFactorShift {
    pub(crate) inner: RiskFactorShift,
}

#[pymethods]
impl PyRiskFactorShift {
    #[doc = pydoc!("finstack_quant.valuations.instruments._market_history", "RiskFactorShift.__init__")]
    #[new]
    #[pyo3(signature = (factor, shift))]
    fn new(factor: PyRef<'_, PyRiskFactorType>, shift: f64) -> Self {
        Self {
            inner: RiskFactorShift {
                factor: factor.inner.clone(),
                shift,
            },
        }
    }

    #[doc = pydoc!("finstack_quant.valuations.instruments._market_history", "RiskFactorShift.factor")]
    #[getter]
    fn factor(&self) -> PyRiskFactorType {
        PyRiskFactorType {
            inner: self.inner.factor.clone(),
        }
    }

    #[doc = pydoc!("finstack_quant.valuations.instruments._market_history", "RiskFactorShift.shift")]
    #[getter]
    fn shift(&self) -> f64 {
        self.inner.shift
    }
}

serde_repr!(PyRiskFactorShift, "RiskFactorShift");
wire_methods!(
    PyRiskFactorShift,
    RiskFactorShift,
    "RiskFactorShift",
    module = "finstack_quant.valuations.instruments._market_history"
);

#[doc = pydoc!("finstack_quant.valuations.instruments._market_history", "MarketScenario")]
#[pyclass(
    name = "MarketScenario",
    module = "finstack_quant.valuations.instruments",
    frozen
)]
#[derive(Clone)]
pub(crate) struct PyMarketScenario {
    pub(crate) inner: MarketScenario,
}

#[pymethods]
impl PyMarketScenario {
    #[doc = pydoc!("finstack_quant.valuations.instruments._market_history", "MarketScenario.__init__")]
    #[new]
    #[pyo3(signature = (date, shifts, *, unshifted_hazard_policies=None))]
    fn new(
        py: Python<'_>,
        date: &Bound<'_, PyAny>,
        shifts: Vec<PyRef<'_, PyRiskFactorShift>>,
        unshifted_hazard_policies: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        let mut inner = MarketScenario::new(
            py_to_date(date)?,
            shifts.iter().map(|shift| shift.inner.clone()).collect(),
        );
        if let Some(policies) =
            opt_py_to_serde(py, unshifted_hazard_policies, "unshifted_hazard_policies")?
        {
            inner.unshifted_hazard_policies = policies;
        }
        Ok(Self { inner })
    }

    #[doc = pydoc!("finstack_quant.valuations.instruments._market_history", "MarketScenario.date")]
    #[getter]
    fn date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.date)
    }

    #[doc = pydoc!("finstack_quant.valuations.instruments._market_history", "MarketScenario.shifts")]
    #[getter]
    fn shifts(&self) -> Vec<PyRiskFactorShift> {
        self.inner
            .shifts
            .iter()
            .cloned()
            .map(|inner| PyRiskFactorShift { inner })
            .collect()
    }
}

serde_repr!(PyMarketScenario, "MarketScenario");
wire_methods!(
    PyMarketScenario,
    MarketScenario,
    "MarketScenario",
    module = "finstack_quant.valuations.instruments._market_history"
);

/// Register the typed historical-VaR scenario classes.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyRiskFactorType>()?;
    m.add_class::<PyRiskFactorShift>()?;
    m.add_class::<PyMarketScenario>()?;
    Ok(())
}

/// Names this module contributes to `finstack_quant.valuations.instruments.__all__`.
pub(crate) const EXPORTS: &[&str] = &["MarketScenario", "RiskFactorShift", "RiskFactorType"];
