//! Pricer bindings — European, Path-Dependent, LSMC.

use super::results::{PyLrmGreeks, PyLsmcResult, PyMoneyEstimate};
use crate::bindings::core::currency::extract_currency;
use crate::bindings::json_bridge::py_to_serde;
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
    #[pyo3(signature = (num_paths=None, seed=None, use_parallel=None))]
    fn new(
        num_paths: Option<usize>,
        seed: Option<u64>,
        use_parallel: Option<bool>,
    ) -> PyResult<Self> {
        convenience::european_pricer(num_paths, seed, use_parallel)
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.monte_carlo._pricers", "EuropeanPricer.price_gbm")]
    #[pyo3(signature = (market, time_grid, currency=None))]
    fn price_gbm(
        &self,
        py: Python<'_>,
        market: &Bound<'_, PyAny>,
        time_grid: &Bound<'_, PyAny>,
        currency: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<PyMoneyEstimate> {
        let market = option_market(market)?;
        let time_grid = py_to_serde(py, time_grid, "TimeGridSpec")?;
        let ccy = currency.map(extract_currency).transpose()?;
        let pricer = &self.inner;
        py.detach(|| pricer.price_gbm(&market, &time_grid, ccy))
            .map(PyMoneyEstimate::from_inner)
            .map_err(core_to_py)
    }

    fn __repr__(&self) -> String {
        format!(
            "EuropeanPricer(num_paths={}, seed={}, use_parallel={})",
            self.inner.num_paths(),
            self.inner.seed(),
            py_bool(self.inner.use_parallel()),
        )
    }
}

py_getters!(PyEuropeanPricer("EuropeanPricer", module = "finstack_quant.models.monte_carlo._pricers") |s| {
    num_paths -> usize = s.inner.num_paths();
    seed -> u64 = s.inner.seed();
    use_parallel -> bool = s.inner.use_parallel();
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
        antithetic=None, use_sobol=None, use_brownian_bridge=None,
    ))]
    fn new(
        num_paths: Option<usize>,
        seed: Option<u64>,
        use_parallel: Option<bool>,
        antithetic: Option<bool>,
        use_sobol: Option<bool>,
        use_brownian_bridge: Option<bool>,
    ) -> PyResult<Self> {
        convenience::path_dependent_pricer(
            num_paths,
            seed,
            use_parallel,
            antithetic,
            use_sobol,
            use_brownian_bridge,
        )
        .map(|inner| Self { inner })
        .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.monte_carlo._pricers", "PathDependentPricer.price_asian")]
    #[pyo3(signature = (market, settings, currency=None))]
    fn price_asian(
        &self,
        py: Python<'_>,
        market: &Bound<'_, PyAny>,
        settings: &Bound<'_, PyAny>,
        currency: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<PyMoneyEstimate> {
        let market = option_market(market)?;
        let settings = py_to_serde(py, settings, "AsianMcSettings")?;
        let ccy = currency.map(extract_currency).transpose()?;
        let pricer = &self.inner;
        py.detach(|| pricer.price_asian(&market, &settings, ccy))
            .map(PyMoneyEstimate::from_inner)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.monte_carlo._pricers", "PathDependentPricer.price_with_lrm_greeks")]
    #[pyo3(signature = (market, settings, currency=None))]
    fn price_with_lrm_greeks(
        &self,
        py: Python<'_>,
        market: &Bound<'_, PyAny>,
        settings: &Bound<'_, PyAny>,
        currency: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<PyLrmGreeks> {
        let market = option_market(market)?;
        let settings = py_to_serde(py, settings, "AsianMcSettings")?;
        let ccy = currency.map(extract_currency).transpose()?;
        let pricer = &self.inner;
        py.detach(|| pricer.price_with_lrm_greeks(&market, &settings, ccy))
            .map(PyLrmGreeks::from_inner)
            .map_err(core_to_py)
    }

    fn __repr__(&self) -> String {
        let config = self.inner.config();
        format!(
            "PathDependentPricer(num_paths={}, seed={}, use_parallel={}, antithetic={}, use_sobol={}, use_brownian_bridge={})",
            config.num_paths,
            config.seed,
            py_bool(config.use_parallel),
            py_bool(config.antithetic),
            py_bool(config.use_sobol),
            py_bool(config.use_brownian_bridge),
        )
    }
}

py_getters!(PyPathDependentPricer("PathDependentPricer", module = "finstack_quant.models.monte_carlo._pricers") |s| {
    num_paths -> usize = s.inner.config().num_paths;
    seed -> u64 = s.inner.config().seed;
    use_parallel -> bool = s.inner.config().use_parallel;
    antithetic -> bool = s.inner.config().antithetic;
    use_sobol -> bool = s.inner.config().use_sobol;
    use_brownian_bridge -> bool = s.inner.config().use_brownian_bridge;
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
    #[pyo3(signature = (
        num_paths=None,
        seed=None,
        use_parallel=None,
        num_steps=None,
        basis=None,
        basis_degree=None,
        antithetic=None,
    ))]
    fn new(
        num_paths: Option<usize>,
        seed: Option<u64>,
        use_parallel: Option<bool>,
        num_steps: Option<usize>,
        basis: Option<&str>,
        basis_degree: Option<usize>,
        antithetic: Option<bool>,
    ) -> PyResult<Self> {
        LsmcPricer::new(
            num_paths,
            seed,
            use_parallel,
            num_steps,
            basis,
            basis_degree,
            antithetic,
        )
        .map(|inner| Self { inner })
        .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.monte_carlo._pricers", "LsmcPricer.price_american")]
    #[pyo3(signature = (market, num_steps=None, currency=None, basis=None, basis_degree=None))]
    fn price_american(
        &self,
        py: Python<'_>,
        market: &Bound<'_, PyAny>,
        num_steps: Option<usize>,
        currency: Option<&Bound<'_, PyAny>>,
        basis: Option<&str>,
        basis_degree: Option<usize>,
    ) -> PyResult<PyLsmcResult> {
        let market = option_market(market)?;
        let currency = currency.map(extract_currency).transpose()?;
        py.detach(|| {
            self.inner
                .price_american(&market, num_steps, currency, basis, basis_degree)
        })
        .map(PyLsmcResult::from_inner)
        .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.monte_carlo._pricers", "LsmcPricer.price_american_unbiased")]
    #[pyo3(signature = (
        market, pricing_seed, num_steps=None, currency=None, basis=None, basis_degree=None,
    ))]
    fn price_american_unbiased(
        slf: PyRef<'_, Self>,
        market: &Bound<'_, PyAny>,
        pricing_seed: u64,
        num_steps: Option<usize>,
        currency: Option<&Bound<'_, PyAny>>,
        basis: Option<&str>,
        basis_degree: Option<usize>,
    ) -> PyResult<PyLsmcResult> {
        let market = option_market(market)?;
        let currency = currency.map(extract_currency).transpose()?;
        let pricer = &slf.inner;
        slf.py()
            .detach(|| {
                pricer.price_american_unbiased(
                    &market,
                    pricing_seed,
                    num_steps,
                    currency,
                    basis,
                    basis_degree,
                )
            })
            .map(PyLsmcResult::from_inner)
            .map_err(core_to_py)
    }

    fn __repr__(&self) -> String {
        format!(
            "LsmcPricer(num_paths={}, seed={}, use_parallel={}, antithetic={}, num_steps={}, basis='{}', basis_degree={})",
            self.inner.pricer().config().num_paths,
            self.inner.pricer().config().seed,
            py_bool(self.inner.pricer().config().use_parallel),
            py_bool(self.inner.pricer().config().antithetic),
            self.inner.num_steps(),
            self.inner.basis().as_str(),
            self.inner.basis_degree(),
        )
    }
}

py_getters!(PyLsmcPricer("LsmcPricer", module = "finstack_quant.models.monte_carlo._pricers") |s| {
    num_paths -> usize = s.inner.pricer().config().num_paths;
    seed -> u64 = s.inner.pricer().config().seed;
    use_parallel -> bool = s.inner.pricer().config().use_parallel;
    antithetic -> bool = s.inner.pricer().config().antithetic;
    basis -> &'static str = s.inner.basis().as_str();
    basis_degree -> usize = s.inner.basis_degree();
});

pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyEuropeanPricer>()?;
    m.add_class::<PyPathDependentPricer>()?;
    m.add_class::<PyLsmcPricer>()?;
    Ok(())
}
