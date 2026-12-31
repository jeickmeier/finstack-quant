//! Pricer bindings — European, Path-Dependent, LSMC.

use super::results::{PyLrmGreeks, PyLsmcResult, PyMonteCarloResult};
use crate::bindings::core::currency::extract_currency;
use crate::bindings::dataframe_utils::integer;
use crate::bindings::json_bridge::{opt_py_to_serde, py_to_serde, serde_to_py};
use crate::bindings::macros::py_getters;
use crate::bindings::models::closed_form::option_market;
use crate::bindings::pydoc::pydoc;
use crate::bindings::repr_support::py_bool;
use crate::errors::core_to_py;
use finstack_quant_models::monte_carlo::convenience;
use finstack_quant_models::monte_carlo::pricer::european::EuropeanPricer;
use finstack_quant_models::monte_carlo::pricer::lsmc::LsmcPricer;
use finstack_quant_models::monte_carlo::pricer::path_dependent::PathDependentPricer;
use pyo3::prelude::*;

#[doc = pydoc!("finstack_quant.models.monte_carlo._pricers", "EuropeanPricer")]
#[pyclass(
    name = "EuropeanPricer",
    module = "finstack_quant.models.monte_carlo",
    frozen
)]
pub struct PyEuropeanPricer {
    inner: EuropeanPricer,
}

#[pymethods]
impl PyEuropeanPricer {
    #[doc = pydoc!("finstack_quant.models.monte_carlo._pricers", "EuropeanPricer.__init__")]
    #[new]
    #[pyo3(signature = (num_paths, seed, use_parallel, antithetic))]
    fn new(
        #[pyo3(from_py_with = integer)] num_paths: usize,
        #[pyo3(from_py_with = integer)] seed: u64,
        use_parallel: bool,
        antithetic: bool,
    ) -> PyResult<Self> {
        EuropeanPricer::new(num_paths, seed, use_parallel, antithetic)
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.monte_carlo._pricers", "EuropeanPricer.price_gbm")]
    #[pyo3(signature = (market, time_grid, currency, capture=None))]
    fn price_gbm(
        &self,
        py: Python<'_>,
        market: &Bound<'_, PyAny>,
        time_grid: &Bound<'_, PyAny>,
        currency: &Bound<'_, PyAny>,
        capture: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<PyMonteCarloResult> {
        let market = option_market(market)?;
        let time_grid = py_to_serde(py, time_grid, "TimeGridSpec")?;
        let ccy = extract_currency(currency)?;
        let owned = opt_py_to_serde(py, capture, "PathRequest")?
            .map(|request| self.inner.clone().with_capture(request));
        let pricer = owned.as_ref().unwrap_or(&self.inner);
        py.detach(|| pricer.price_gbm(&market, &time_grid, ccy))
            .map(PyMonteCarloResult::from_inner)
            .map_err(core_to_py)
    }

    fn __repr__(&self) -> String {
        format!(
            "EuropeanPricer(num_paths={}, seed={}, use_parallel={}, antithetic={})",
            self.inner.num_paths(),
            self.inner.seed(),
            py_bool(self.inner.use_parallel()),
            py_bool(self.inner.antithetic()),
        )
    }
}

py_getters!(PyEuropeanPricer("EuropeanPricer", module = "finstack_quant.models.monte_carlo._pricers") |s| {
    num_paths -> usize = s.inner.num_paths();
    seed -> u64 = s.inner.seed();
    use_parallel -> bool = s.inner.use_parallel();
    antithetic -> bool = s.inner.antithetic();
});

#[doc = pydoc!("finstack_quant.models.monte_carlo._pricers", "PathDependentPricer")]
#[pyclass(
    name = "PathDependentPricer",
    module = "finstack_quant.models.monte_carlo",
    frozen
)]
pub struct PyPathDependentPricer {
    inner: PathDependentPricer,
}

#[pymethods]
impl PyPathDependentPricer {
    #[doc = pydoc!("finstack_quant.models.monte_carlo._pricers", "PathDependentPricer.__init__")]
    #[new]
    #[pyo3(signature = (
        num_paths=None, seed=None, use_parallel=None,
        antithetic=None, sobol=None,
    ))]
    fn new(
        py: Python<'_>,
        #[pyo3(from_py_with = integer)] num_paths: Option<usize>,
        #[pyo3(from_py_with = integer)] seed: Option<u64>,
        use_parallel: Option<bool>,
        antithetic: Option<bool>,
        sobol: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        convenience::path_dependent_pricer(
            num_paths,
            seed,
            use_parallel,
            antithetic,
            opt_py_to_serde(py, sobol, "SobolProfile")?,
        )
        .map(|inner| Self { inner })
        .map_err(core_to_py)
    }

    #[getter]
    #[doc = pydoc!("finstack_quant.models.monte_carlo._pricers", "PathDependentPricer.sobol")]
    fn sobol<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.config().sobol)
    }

    #[doc = pydoc!("finstack_quant.models.monte_carlo._pricers", "PathDependentPricer.price_asian")]
    #[pyo3(signature = (market, settings, currency, capture=None))]
    fn price_asian(
        &self,
        py: Python<'_>,
        market: &Bound<'_, PyAny>,
        settings: &Bound<'_, PyAny>,
        currency: &Bound<'_, PyAny>,
        capture: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<PyMonteCarloResult> {
        let market = option_market(market)?;
        let settings = py_to_serde(py, settings, "AsianMcSettings")?;
        let ccy = extract_currency(currency)?;
        let owned = opt_py_to_serde(py, capture, "PathRequest")?
            .map(|request| self.inner.clone().with_capture(request));
        let pricer = owned.as_ref().unwrap_or(&self.inner);
        py.detach(|| pricer.price_asian(&market, &settings, ccy))
            .map(PyMonteCarloResult::from_inner)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.monte_carlo._pricers", "PathDependentPricer.price_with_lrm_greeks")]
    #[pyo3(signature = (market, settings, currency))]
    fn price_with_lrm_greeks(
        &self,
        py: Python<'_>,
        market: &Bound<'_, PyAny>,
        settings: &Bound<'_, PyAny>,
        currency: &Bound<'_, PyAny>,
    ) -> PyResult<PyLrmGreeks> {
        let market = option_market(market)?;
        let settings = py_to_serde(py, settings, "AsianMcSettings")?;
        let ccy = extract_currency(currency)?;
        let pricer = &self.inner;
        py.detach(|| pricer.price_with_lrm_greeks(&market, &settings, ccy))
            .map(PyLrmGreeks::from_inner)
            .map_err(core_to_py)
    }

    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        let config = self.inner.config();
        if config.sobol.is_some() {
            let profile = self.sobol(py)?.repr()?.extract::<String>()?;
            return Ok(format!("PathDependentPricer(sobol={profile})"));
        }
        Ok(format!(
            "PathDependentPricer(num_paths={}, seed={}, use_parallel={}, antithetic={})",
            config.num_paths,
            config.seed,
            py_bool(config.use_parallel),
            py_bool(config.antithetic),
        ))
    }
}

py_getters!(PyPathDependentPricer("PathDependentPricer", module = "finstack_quant.models.monte_carlo._pricers") |s| {
    num_paths -> usize = s.inner.config().num_paths;
    seed -> u64 = s.inner.config().seed;
    use_parallel -> bool = s.inner.config().use_parallel;
    antithetic -> bool = s.inner.config().antithetic;
});

#[doc = pydoc!("finstack_quant.models.monte_carlo._pricers", "LsmcPricer")]
#[pyclass(
    name = "LsmcPricer",
    module = "finstack_quant.models.monte_carlo",
    frozen
)]
pub struct PyLsmcPricer {
    inner: LsmcPricer,
}

#[pymethods]
impl PyLsmcPricer {
    #[doc = pydoc!("finstack_quant.models.monte_carlo._pricers", "LsmcPricer.__init__")]
    #[new]
    fn new(py: Python<'_>, settings: &Bound<'_, PyAny>) -> PyResult<Self> {
        LsmcPricer::new(py_to_serde(py, settings, "LsmcSettings")?)
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.monte_carlo._pricers", "LsmcPricer.price_american")]
    #[pyo3(signature = (market, capture=None))]
    fn price_american(
        &self,
        py: Python<'_>,
        market: &Bound<'_, PyAny>,
        capture: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<PyLsmcResult> {
        let market = option_market(market)?;
        let owned = opt_py_to_serde(py, capture, "PathRequest")?
            .map(|request| self.inner.clone().with_capture(request));
        let pricer = owned.as_ref().unwrap_or(&self.inner);
        py.detach(|| pricer.price_american(&market))
            .map(PyLsmcResult::from_inner)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.monte_carlo._pricers", "LsmcPricer.price_american_unbiased")]
    #[pyo3(signature = (market, pricing_start, capture=None))]
    fn price_american_unbiased(
        &self,
        py: Python<'_>,
        market: &Bound<'_, PyAny>,
        #[pyo3(from_py_with = integer)] pricing_start: u64,
        capture: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<PyLsmcResult> {
        let market = option_market(market)?;
        let owned = opt_py_to_serde(py, capture, "PathRequest")?
            .map(|request| self.inner.clone().with_capture(request));
        let pricer = owned.as_ref().unwrap_or(&self.inner);
        py.detach(|| pricer.price_american_unbiased(&market, pricing_start))
            .map(PyLsmcResult::from_inner)
            .map_err(core_to_py)
    }

    fn __repr__(&self) -> String {
        format!("LsmcPricer({:?})", self.inner.settings())
    }
}

py_getters!(PyLsmcPricer("LsmcPricer", module = "finstack_quant.models.monte_carlo._pricers") |s| {
    training_paths -> usize = s.inner.settings().training_paths;
    num_paths -> usize = s.inner.settings().num_paths;
    seed -> u64 = s.inner.settings().seed;
    use_parallel -> bool = s.inner.settings().use_parallel;
    antithetic -> bool = s.inner.settings().antithetic;
    basis_degree -> usize = s.inner.settings().basis_degree;
});

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyEuropeanPricer>()?;
    m.add_class::<PyPathDependentPricer>()?;
    m.add_class::<PyLsmcPricer>()?;
    Ok(())
}
