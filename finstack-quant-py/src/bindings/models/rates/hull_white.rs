//! Python bindings for `finstack_quant_models::rates::hull_white`.
//!
//! Exposes the product-independent Hull-White one-factor parameter set and
//! the closed-form scalar kernels (convexity adjustment, bond-price
//! volatility, zero-coupon bond options, ATM caplet Normal quote, cap/floor
//! pricing). Quote preparation and fitting live in `finstack_quant.calibration`.

use crate::bindings::core::market_data::curves::PyDiscountCurve;
use crate::bindings::macros::{py_getters, serde_repr, wire_methods};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_models::rates::clock::ModelDiscountCurve;
use finstack_quant_models::rates::hull_white::{self, HullWhiteParams};
use pyo3::prelude::*;
use pyo3::types::{PyModule, PyType};

#[doc = pydoc!("finstack_quant.models.rates.hull_white", "HullWhiteParams")]
#[pyclass(
    name = "HullWhiteParams",
    module = "finstack_quant.models.rates.hull_white",
    frozen,
    eq,
    from_py_object
)]
#[derive(Clone, Debug, PartialEq)]
pub struct PyHullWhiteParams {
    pub(crate) inner: HullWhiteParams,
}

impl PyHullWhiteParams {
    pub(crate) fn from_inner(inner: HullWhiteParams) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyHullWhiteParams {
    #[new]
    #[pyo3(text_signature = "(kappa, sigma)")]
    fn new(kappa: f64, sigma: f64) -> PyResult<Self> {
        HullWhiteParams::constant(kappa, sigma)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.rates.hull_white", "HullWhiteParams.piecewise")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, kappa, times, values)")]
    fn piecewise(
        _cls: &Bound<'_, PyType>,
        kappa: f64,
        times: Vec<f64>,
        values: Vec<f64>,
    ) -> PyResult<Self> {
        HullWhiteParams::piecewise(kappa, times, values)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.rates.hull_white", "HullWhiteParams.get_times")]
    fn get_times(&self) -> Vec<f64> {
        self.inner.get_times().to_vec()
    }

    #[doc = pydoc!("finstack_quant.models.rates.hull_white", "HullWhiteParams.get_values")]
    fn get_values(&self) -> Vec<f64> {
        self.inner.get_values().to_vec()
    }

    #[doc = pydoc!("finstack_quant.models.rates.hull_white", "HullWhiteParams.get_sigma")]
    #[pyo3(text_signature = "($self, t)")]
    fn get_sigma(&self, t: f64) -> PyResult<f64> {
        self.inner.get_sigma(t).map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.rates.hull_white", "HullWhiteParams.state_variance")]
    #[pyo3(text_signature = "($self, t)")]
    fn state_variance(&self, t: f64) -> PyResult<f64> {
        self.inner.state_variance(t).map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.rates.hull_white", "HullWhiteParams.state_covariance")]
    #[pyo3(text_signature = "($self, left_time, right_time)")]
    fn state_covariance(&self, left_time: f64, right_time: f64) -> PyResult<f64> {
        self.inner
            .state_covariance(left_time, right_time)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.rates.hull_white", "HullWhiteParams.bond_vol")]
    #[pyo3(text_signature = "($self, t, expiry, maturity)")]
    fn bond_vol(&self, t: f64, expiry: f64, maturity: f64) -> PyResult<f64> {
        self.inner.bond_vol(t, expiry, maturity).map_err(core_to_py)
    }
}

serde_repr!(PyHullWhiteParams, "HullWhiteParams");

py_getters!(PyHullWhiteParams("HullWhiteParams", module = "finstack_quant.models.rates.hull_white") |s| {
    kappa -> f64 = s.inner.kappa();
});

wire_methods!(
    PyHullWhiteParams,
    HullWhiteParams,
    "HullWhiteParams",
    module = "finstack_quant.models.rates.hull_white"
);

#[doc = pydoc!("finstack_quant.models.rates.hull_white", "hw1f_convexity_adjustment")]
#[pyfunction]
#[pyo3(text_signature = "(params, valuation_time, t_settle, t_end, accrual, futures_rate)")]
fn hw1f_convexity_adjustment(
    params: &PyHullWhiteParams,
    valuation_time: f64,
    t_settle: f64,
    t_end: f64,
    accrual: f64,
    futures_rate: f64,
) -> PyResult<f64> {
    hull_white::hw1f_convexity_adjustment(
        &params.inner,
        valuation_time,
        t_settle,
        t_end,
        accrual,
        futures_rate,
    )
    .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models.rates.hull_white", "hw1f_zcb_option_price")]
#[pyfunction]
#[pyo3(text_signature = "(p0_expiry, p0_maturity, strike, bond_vol, is_call)")]
fn hw1f_zcb_option_price(
    p0_expiry: f64,
    p0_maturity: f64,
    strike: f64,
    bond_vol: f64,
    is_call: bool,
) -> PyResult<f64> {
    hull_white::hw1f_zcb_option_price(p0_expiry, p0_maturity, strike, bond_vol, is_call)
        .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models.rates.hull_white", "hw1f_caplet_forward_rate_normal_vol")]
#[pyfunction]
#[pyo3(text_signature = "(params, period, factors, price_abs_tol, price_rel_tol)")]
fn hw1f_caplet_forward_rate_normal_vol(
    params: &PyHullWhiteParams,
    period: (f64, f64, f64, f64, f64),
    factors: (f64, f64, f64),
    price_abs_tol: f64,
    price_rel_tol: f64,
) -> PyResult<f64> {
    let (t_fix, t_start, t_end, t_pay, accrual) = period;
    let (pf_start, pf_end, pd_pay) = factors;
    let period = hull_white::TermCapletPeriod {
        t_fix,
        t_start,
        t_end,
        t_pay,
        accrual,
        pf_start,
        pf_end,
        pd_pay,
    };
    hull_white::hw1f_caplet_forward_rate_normal_vol(
        &params.inner,
        &period,
        price_abs_tol,
        price_rel_tol,
    )
    .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models.rates.hull_white", "hw1f_cap_floor_price")]
#[pyfunction]
#[pyo3(signature = (params, periods, strike, is_cap, discount_curve, forward_curve))]
#[pyo3(text_signature = "(params, periods, strike, is_cap, discount_curve, forward_curve)")]
fn hw1f_cap_floor_price(
    params: &PyHullWhiteParams,
    periods: Vec<(f64, f64, f64, f64, f64)>,
    strike: f64,
    is_cap: bool,
    discount_curve: PyRef<'_, PyDiscountCurve>,
    forward_curve: PyRef<'_, PyDiscountCurve>,
) -> PyResult<f64> {
    let py = discount_curve.py();
    let params = &params.inner;
    let discount = &discount_curve.inner;
    let forward = &forward_curve.inner;
    py.detach(|| {
        let as_of = discount.base_date();
        let projection = ModelDiscountCurve::new(forward.as_ref(), as_of)?;
        let payment = ModelDiscountCurve::new(discount.as_ref(), as_of)?;
        let discount_df = |t| payment.get_df(t);
        let forward_df = |t| projection.get_df(t);
        hull_white::hw1f_cap_floor_price(
            params,
            &discount_df,
            &forward_df,
            &periods,
            strike,
            is_cap,
        )
    })
    .map_err(core_to_py)
}

/// Build the `finstack_quant.models.rates.hull_white` submodule.
pub fn register(parent: &Bound<'_, PyModule>) -> PyResult<()> {
    crate::bindings::module_utils::register_submodule(
        parent,
        "hull_white",
        pydoc!("finstack_quant.models.rates.hull_white", "__module__"),
        &[
            "HullWhiteParams",
            "hw1f_cap_floor_price",
            "hw1f_caplet_forward_rate_normal_vol",
            "hw1f_convexity_adjustment",
            "hw1f_zcb_option_price",
        ],
        |m| {
            m.add_class::<PyHullWhiteParams>()?;
            m.add_function(wrap_pyfunction!(hw1f_cap_floor_price, m)?)?;
            m.add_function(wrap_pyfunction!(hw1f_caplet_forward_rate_normal_vol, m)?)?;
            m.add_function(wrap_pyfunction!(hw1f_convexity_adjustment, m)?)?;
            m.add_function(wrap_pyfunction!(hw1f_zcb_option_price, m)?)?;
            Ok(())
        },
    )
}
