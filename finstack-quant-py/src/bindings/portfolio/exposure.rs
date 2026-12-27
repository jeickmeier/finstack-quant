//! Typed portfolio and instrument path-exposure bindings.

use crate::bindings::core::config::PyFinstackConfig;
use crate::bindings::core::currency::extract_currency;
use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::core::money::PyMoney;
use crate::bindings::date_utils::{dates_from_py, dates_to_pylist};
use crate::bindings::extract::extract_instrument;
use crate::bindings::json_bridge::py_to_serde;
use crate::bindings::macros::{py_getters, py_py_getters, serde_getters, serde_repr, wire_methods};
use crate::bindings::margin::PyExposureProfile;
use crate::bindings::margin::types::{PyCsaSpec, PyNettingSetId};
use crate::bindings::portfolio::container::PyPortfolio;
use crate::bindings::pydoc::pydoc;
use crate::errors::{core_to_py, portfolio_to_py};
use finstack_quant_portfolio::exposure::{self, ExposureCashVm, ExposureSimulationConfig};
use pyo3::prelude::*;

#[doc = pydoc!("finstack_quant.portfolio._exposure", "ExposureCashVm")]
#[pyclass(name = "ExposureCashVm", module = "finstack_quant.portfolio", frozen)]
struct PyExposureCashVm {
    inner: ExposureCashVm,
}

serde_repr!(PyExposureCashVm, "ExposureCashVm");
wire_methods!(
    PyExposureCashVm,
    ExposureCashVm,
    "ExposureCashVm",
    module = "finstack_quant.portfolio._exposure"
);
py_getters!(PyExposureCashVm("ExposureCashVm", module = "finstack_quant.portfolio._exposure") |s| {
    terms -> PyCsaSpec = PyCsaSpec {
        inner: s.inner.terms.clone(),
    };
    opening_settled -> PyMoney = PyMoney::from_inner(s.inner.opening_settled);
});

#[pymethods]
impl PyExposureCashVm {
    #[new]
    #[pyo3(signature = (*, terms, opening_settled))]
    #[doc = pydoc!("finstack_quant.portfolio._exposure", "ExposureCashVm.__init__")]
    fn new(terms: &PyCsaSpec, opening_settled: &PyMoney) -> Self {
        Self {
            inner: ExposureCashVm {
                terms: terms.inner.clone(),
                opening_settled: opening_settled.inner,
            },
        }
    }
}

#[doc = pydoc!("finstack_quant.portfolio._exposure", "ExposureSimulationConfig")]
#[pyclass(
    name = "ExposureSimulationConfig",
    module = "finstack_quant.portfolio",
    frozen
)]
struct PyExposureSimulationConfig {
    inner: ExposureSimulationConfig,
}

serde_repr!(PyExposureSimulationConfig, "ExposureSimulationConfig");
wire_methods!(
    PyExposureSimulationConfig,
    ExposureSimulationConfig,
    "ExposureSimulationConfig",
    module = "finstack_quant.portfolio._exposure"
);
py_getters!(PyExposureSimulationConfig("ExposureSimulationConfig", module = "finstack_quant.portfolio._exposure") |s| {
    netting_set -> PyNettingSetId = PyNettingSetId {
        inner: s.inner.netting_set.clone(),
    };
    netting_source_id -> String = s.inner.netting_source_id.clone();
    position_ids -> Vec<String> = s.inner.position_ids.clone();
    cash_vm -> Option<PyExposureCashVm> = s
        .inner
        .cash_vm
        .clone()
        .map(|inner| PyExposureCashVm { inner });
});
py_py_getters!(PyExposureSimulationConfig("ExposureSimulationConfig", module = "finstack_quant.portfolio._exposure") |s, py, 'py| {
    dates -> PyResult<Vec<Bound<'py, PyAny>>> = dates_to_pylist(py, &s.inner.dates);
});
serde_getters!(
    PyExposureSimulationConfig(
        "ExposureSimulationConfig",
        module = "finstack_quant.portfolio._exposure"
    ) | s
        | {
            factors = &s.inner.factors;
            simulation = &s.inner.simulation;
        }
);

#[pymethods]
impl PyExposureSimulationConfig {
    #[new]
    #[pyo3(signature = (*, netting_set, netting_source_id, position_ids, dates, factors, simulation, cash_vm=None))]
    #[doc = pydoc!("finstack_quant.portfolio._exposure", "ExposureSimulationConfig.__init__")]
    fn new(
        netting_set: &PyNettingSetId,
        netting_source_id: String,
        position_ids: Vec<String>,
        dates: Vec<Bound<'_, PyAny>>,
        factors: &Bound<'_, PyAny>,
        simulation: &Bound<'_, PyAny>,
        cash_vm: Option<&PyExposureCashVm>,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: ExposureSimulationConfig {
                netting_set: netting_set.inner.clone(),
                netting_source_id,
                position_ids,
                dates: dates_from_py(&dates)?,
                factors: py_to_serde(factors.py(), factors, "exposure factor mappings")?,
                simulation: py_to_serde(
                    simulation.py(),
                    simulation,
                    "exposure path specification",
                )?,
                cash_vm: cash_vm.map(|vm| vm.inner.clone()),
            },
        })
    }
}

#[pyfunction]
#[doc = pydoc!("finstack_quant.portfolio._exposure", "portfolio_exposure_profile")]
fn portfolio_exposure_profile(
    portfolio: PyRef<'_, PyPortfolio>,
    market: PyRef<'_, PyMarketContext>,
    pricing: &PyFinstackConfig,
    spec: &PyExposureSimulationConfig,
) -> PyResult<PyExposureProfile> {
    let py = portfolio.py();
    let portfolio = &portfolio.inner;
    let market = &market.inner;
    let inner = py
        .detach(|| {
            exposure::portfolio_exposure_profile(portfolio, market, &pricing.inner, &spec.inner)
        })
        .map_err(portfolio_to_py)?;
    Ok(PyExposureProfile::from_inner(inner))
}

#[pyfunction]
#[doc = pydoc!("finstack_quant.portfolio._exposure", "instrument_exposure_profile")]
fn instrument_exposure_profile(
    instrument: &Bound<'_, PyAny>,
    currency: &Bound<'_, PyAny>,
    market: PyRef<'_, PyMarketContext>,
    pricing: &PyFinstackConfig,
    spec: &PyExposureSimulationConfig,
) -> PyResult<PyExposureProfile> {
    let py = market.py();
    let instrument = extract_instrument(instrument)?
        .into_parsed(None, None)
        .map_err(core_to_py)?;
    let market = &market.inner;
    let currency = extract_currency(currency)?;
    let inner = py
        .detach(|| {
            exposure::instrument_exposure_profile(
                instrument.as_instrument(),
                currency,
                market,
                &pricing.inner,
                &spec.inner,
            )
        })
        .map_err(portfolio_to_py)?;
    Ok(PyExposureProfile::from_inner(inner))
}

pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<PyExposureSimulationConfig>()?;
    module.add_class::<PyExposureCashVm>()?;
    module.add_function(wrap_pyfunction!(portfolio_exposure_profile, module)?)?;
    module.add_function(wrap_pyfunction!(instrument_exposure_profile, module)?)?;
    Ok(())
}
