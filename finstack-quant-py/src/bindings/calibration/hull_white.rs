//! `finstack_quant.calibration.hull_white`: direct Hull-White one-factor calibrators.

use super::report::PyCalibrationReport;
use crate::bindings::core::market_data::curves::PyDiscountCurve;
use crate::bindings::macros::wire_methods;
use crate::bindings::models::rates::hull_white::PyHullWhiteParams;
use crate::errors::{core_to_py, value_error};
use finstack_quant_calibration::hull_white::{
    self as rust_hw, CapFloorCalibrationConfig, CapFloorQuote, PiecewiseSigmaCalibrationConfig,
    SwaptionQuote,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_models::rates::hull_white::HullWhiteCalibrationParams;
use pyo3::prelude::*;
use pyo3::types::PyList;
use std::sync::Arc;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration.hull_white", "SwaptionQuote")]
#[pyclass(
    name = "SwaptionQuote",
    module = "finstack_quant.calibration.hull_white",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PySwaptionQuote {
    pub(crate) inner: SwaptionQuote,
}

#[pymethods]
impl PySwaptionQuote {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration.hull_white", "SwaptionQuote.__init__")]
    #[new]
    #[pyo3(text_signature = "(expiry, tenor, volatility, is_normal_vol)")]
    fn new(expiry: f64, tenor: f64, volatility: f64, is_normal_vol: bool) -> PyResult<Self> {
        SwaptionQuote::new(expiry, tenor, volatility, is_normal_vol)
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    fn __repr__(&self) -> String {
        format!(
            "SwaptionQuote(expiry={}, tenor={}, volatility={}, is_normal_vol={})",
            self.inner.expiry,
            self.inner.tenor,
            self.inner.volatility,
            if self.inner.is_normal_vol {
                "True"
            } else {
                "False"
            }
        )
    }
}

crate::bindings::macros::py_getters!(PySwaptionQuote |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration.hull_white", "SwaptionQuote.expiry")]
    expiry -> f64 = s.inner.expiry;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration.hull_white", "SwaptionQuote.tenor")]
    tenor -> f64 = s.inner.tenor;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration.hull_white", "SwaptionQuote.volatility")]
    volatility -> f64 = s.inner.volatility;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration.hull_white", "SwaptionQuote.is_normal_vol")]
    is_normal_vol -> bool = s.inner.is_normal_vol;
});

wire_methods!(
    PySwaptionQuote,
    SwaptionQuote,
    "SwaptionQuote",
    module = "finstack_quant.calibration.hull_white"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration.hull_white", "CapFloorQuote")]
#[pyclass(
    name = "CapFloorQuote",
    module = "finstack_quant.calibration.hull_white",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyCapFloorQuote {
    pub(crate) inner: CapFloorQuote,
}

#[pymethods]
impl PyCapFloorQuote {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration.hull_white", "CapFloorQuote.__init__")]
    #[new]
    #[pyo3(text_signature = "(maturity, strike, volatility, is_cap, is_normal_vol)")]
    fn new(
        maturity: f64,
        strike: f64,
        volatility: f64,
        is_cap: bool,
        is_normal_vol: bool,
    ) -> PyResult<Self> {
        CapFloorQuote::new(maturity, strike, volatility, is_cap, is_normal_vol)
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    fn __repr__(&self) -> String {
        format!(
            "CapFloorQuote(maturity={}, strike={}, volatility={}, is_cap={}, is_normal_vol={})",
            self.inner.maturity,
            self.inner.strike,
            self.inner.volatility,
            if self.inner.is_cap { "True" } else { "False" },
            if self.inner.is_normal_vol {
                "True"
            } else {
                "False"
            }
        )
    }
}

crate::bindings::macros::py_getters!(PyCapFloorQuote |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration.hull_white", "CapFloorQuote.maturity")]
    maturity -> f64 = s.inner.maturity;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration.hull_white", "CapFloorQuote.strike")]
    strike -> f64 = s.inner.strike;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration.hull_white", "CapFloorQuote.volatility")]
    volatility -> f64 = s.inner.volatility;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration.hull_white", "CapFloorQuote.is_cap")]
    is_cap -> bool = s.inner.is_cap;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration.hull_white", "CapFloorQuote.is_normal_vol")]
    is_normal_vol -> bool = s.inner.is_normal_vol;
});

wire_methods!(
    PyCapFloorQuote,
    CapFloorQuote,
    "CapFloorQuote",
    module = "finstack_quant.calibration.hull_white"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration.hull_white", "HullWhiteCalibrationParams")]
#[pyclass(
    name = "HullWhiteCalibrationParams",
    module = "finstack_quant.calibration.hull_white",
    frozen,
    skip_from_py_object,
    eq
)]
#[derive(Clone, PartialEq)]
pub struct PyHullWhiteCalibrationParams {
    pub(crate) inner: HullWhiteCalibrationParams,
}

#[pymethods]
impl PyHullWhiteCalibrationParams {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration.hull_white", "HullWhiteCalibrationParams.__init__")]
    #[new]
    #[pyo3(text_signature = "(kappa, sigma)")]
    fn new(kappa: f64, sigma: f64) -> PyResult<Self> {
        HullWhiteCalibrationParams::new(kappa, sigma)
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    fn __repr__(&self) -> String {
        format!(
            "HullWhiteCalibrationParams(kappa={}, sigma={})",
            self.inner.kappa, self.inner.sigma
        )
    }
}

crate::bindings::macros::py_getters!(PyHullWhiteCalibrationParams |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration.hull_white", "HullWhiteCalibrationParams.kappa")]
    kappa -> f64 = s.inner.kappa;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration.hull_white", "HullWhiteCalibrationParams.sigma")]
    sigma -> f64 = s.inner.sigma;
});

wire_methods!(
    PyHullWhiteCalibrationParams,
    HullWhiteCalibrationParams,
    "HullWhiteCalibrationParams",
    module = "finstack_quant.calibration.hull_white"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration.hull_white", "CapFloorCalibrationConfig")]
#[pyclass(
    name = "CapFloorCalibrationConfig",
    module = "finstack_quant.calibration.hull_white",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyCapFloorCalibrationConfig {
    pub(crate) inner: CapFloorCalibrationConfig,
}

#[pymethods]
impl PyCapFloorCalibrationConfig {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration.hull_white", "CapFloorCalibrationConfig.__init__")]
    #[new]
    #[pyo3(signature = (fit_tolerance, frequency = "semi_annual", fixed_kappa = None, initial_guess = None))]
    #[pyo3(
        text_signature = "(fit_tolerance, frequency='semi_annual', fixed_kappa=None, initial_guess=None)"
    )]
    fn new(
        fit_tolerance: f64,
        frequency: &str,
        fixed_kappa: Option<f64>,
        initial_guess: Option<PyRef<'_, PyHullWhiteCalibrationParams>>,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: CapFloorCalibrationConfig {
                fit_tolerance,
                frequency: frequency.parse().map_err(core_to_py)?,
                fixed_kappa,
                initial_guess: initial_guess.map(|p| p.inner),
            },
        })
    }

    fn __repr__(&self) -> String {
        format!(
            "CapFloorCalibrationConfig(fit_tolerance={}, frequency={:?}, fixed_kappa={}, initial_guess={})",
            self.inner.fit_tolerance,
            self.frequency(),
            self.inner
                .fixed_kappa
                .map_or("None".to_string(), |k| k.to_string()),
            self.initial_guess()
                .map_or("None".to_string(), |p| p.__repr__())
        )
    }
}

crate::bindings::macros::py_getters!(PyCapFloorCalibrationConfig |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration.hull_white", "CapFloorCalibrationConfig.fit_tolerance")]
    fit_tolerance -> f64 = s.inner.fit_tolerance;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration.hull_white", "CapFloorCalibrationConfig.frequency")]
    frequency -> String = s.inner.frequency.to_string();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration.hull_white", "CapFloorCalibrationConfig.fixed_kappa")]
    fixed_kappa -> Option<f64> = s.inner.fixed_kappa;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration.hull_white", "CapFloorCalibrationConfig.initial_guess")]
    initial_guess -> Option<PyHullWhiteCalibrationParams> = s.inner
        .initial_guess
        .map(|inner| PyHullWhiteCalibrationParams { inner });
});

wire_methods!(
    PyCapFloorCalibrationConfig,
    CapFloorCalibrationConfig,
    "CapFloorCalibrationConfig",
    module = "finstack_quant.calibration.hull_white"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration.hull_white", "PiecewiseSigmaCalibrationConfig")]
#[pyclass(
    name = "PiecewiseSigmaCalibrationConfig",
    module = "finstack_quant.calibration.hull_white",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyPiecewiseSigmaCalibrationConfig {
    pub(crate) inner: PiecewiseSigmaCalibrationConfig,
}

#[pymethods]
impl PyPiecewiseSigmaCalibrationConfig {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration.hull_white", "PiecewiseSigmaCalibrationConfig.__init__")]
    #[new]
    #[pyo3(signature = (fixed_kappa, sigma_min, sigma_max, fit_tolerance, frequency = "semi_annual"))]
    #[pyo3(
        text_signature = "(fixed_kappa, sigma_min, sigma_max, fit_tolerance, frequency='semi_annual')"
    )]
    fn new(
        fixed_kappa: f64,
        sigma_min: f64,
        sigma_max: f64,
        fit_tolerance: f64,
        frequency: &str,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: PiecewiseSigmaCalibrationConfig {
                fit_tolerance,
                fixed_kappa,
                sigma_min,
                sigma_max,
                frequency: frequency.parse().map_err(core_to_py)?,
            },
        })
    }

    fn __repr__(&self) -> String {
        format!(
            "PiecewiseSigmaCalibrationConfig(fixed_kappa={}, sigma_min={}, sigma_max={}, fit_tolerance={}, frequency={:?})",
            self.inner.fixed_kappa,
            self.inner.sigma_min,
            self.inner.sigma_max,
            self.inner.fit_tolerance,
            self.frequency()
        )
    }
}

crate::bindings::macros::py_getters!(PyPiecewiseSigmaCalibrationConfig |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration.hull_white", "PiecewiseSigmaCalibrationConfig.fit_tolerance")]
    fit_tolerance -> f64 = s.inner.fit_tolerance;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration.hull_white", "PiecewiseSigmaCalibrationConfig.fixed_kappa")]
    fixed_kappa -> f64 = s.inner.fixed_kappa;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration.hull_white", "PiecewiseSigmaCalibrationConfig.sigma_min")]
    sigma_min -> f64 = s.inner.sigma_min;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration.hull_white", "PiecewiseSigmaCalibrationConfig.sigma_max")]
    sigma_max -> f64 = s.inner.sigma_max;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration.hull_white", "PiecewiseSigmaCalibrationConfig.frequency")]
    frequency -> String = s.inner.frequency.to_string();
});

wire_methods!(
    PyPiecewiseSigmaCalibrationConfig,
    PiecewiseSigmaCalibrationConfig,
    "PiecewiseSigmaCalibrationConfig",
    module = "finstack_quant.calibration.hull_white"
);

fn curve_of(curve: &Bound<'_, PyAny>, label: &str) -> PyResult<Arc<DiscountCurve>> {
    curve
        .cast::<PyDiscountCurve>()
        .map(|c| Arc::clone(&c.borrow().inner))
        .map_err(|_| value_error(format!("{label} must be a core.market_data.DiscountCurve")))
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration.hull_white", "calibrate_hull_white_to_swaptions")]
#[pyfunction]
#[pyo3(signature = (discount, quotes, fit_tolerance, frequency = None, initial_guess = None))]
#[pyo3(text_signature = "(discount, quotes, fit_tolerance, frequency=None, initial_guess=None)")]
fn calibrate_hull_white_to_swaptions(
    py: Python<'_>,
    discount: &Bound<'_, PyAny>,
    quotes: Vec<PyRef<'_, PySwaptionQuote>>,
    fit_tolerance: f64,
    frequency: Option<&str>,
    initial_guess: Option<PyRef<'_, PyHullWhiteCalibrationParams>>,
) -> PyResult<(PyHullWhiteCalibrationParams, PyCalibrationReport)> {
    let curve = curve_of(discount, "discount")?;
    let quotes: Vec<SwaptionQuote> = quotes.into_iter().map(|q| q.inner).collect();
    let frequency = frequency
        .map(str::parse::<rust_hw::SwapFrequency>)
        .transpose()
        .map_err(core_to_py)?
        .unwrap_or_default();
    let initial_guess = initial_guess.map(|p| p.inner);
    let (params, report) = py
        .detach(move || {
            rust_hw::calibrate_hull_white_to_swaptions(
                curve.as_ref(),
                &quotes,
                frequency,
                initial_guess,
                fit_tolerance,
            )
        })
        .map_err(core_to_py)?;
    Ok((
        PyHullWhiteCalibrationParams { inner: params },
        PyCalibrationReport::from_inner(report),
    ))
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration.hull_white", "calibrate_hull_white_to_cap_floors")]
#[pyfunction]
#[pyo3(signature = (discount, quotes, config, forward = None))]
#[pyo3(text_signature = "(discount, quotes, config, forward=None)")]
fn calibrate_hull_white_to_cap_floors(
    py: Python<'_>,
    discount: &Bound<'_, PyAny>,
    quotes: Vec<PyRef<'_, PyCapFloorQuote>>,
    config: PyRef<'_, PyCapFloorCalibrationConfig>,
    forward: Option<&Bound<'_, PyAny>>,
) -> PyResult<(PyHullWhiteCalibrationParams, PyCalibrationReport)> {
    let discount = curve_of(discount, "discount")?;
    let forward = match forward {
        Some(curve) if !curve.is_none() => Some(curve_of(curve, "forward")?),
        _ => None,
    };
    let quotes: Vec<CapFloorQuote> = quotes.into_iter().map(|q| q.inner).collect();
    let config = config.inner;
    let (params, report) = py
        .detach(move || {
            rust_hw::calibrate_hull_white_to_cap_floors(
                discount.as_ref(),
                forward.as_deref(),
                &quotes,
                config,
            )
        })
        .map_err(core_to_py)?;
    Ok((
        PyHullWhiteCalibrationParams { inner: params },
        PyCalibrationReport::from_inner(report),
    ))
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration.hull_white", "bootstrap_hull_white_sigma_schedule_to_cap_floors")]
#[pyfunction]
#[pyo3(signature = (discount, quotes, config, forward = None))]
#[pyo3(text_signature = "(discount, quotes, config, forward=None)")]
fn bootstrap_hull_white_sigma_schedule_to_cap_floors(
    py: Python<'_>,
    discount: &Bound<'_, PyAny>,
    quotes: Vec<PyRef<'_, PyCapFloorQuote>>,
    config: PyRef<'_, PyPiecewiseSigmaCalibrationConfig>,
    forward: Option<&Bound<'_, PyAny>>,
) -> PyResult<(PyHullWhiteParams, PyCalibrationReport)> {
    let discount = curve_of(discount, "discount")?;
    let forward = match forward {
        Some(curve) if !curve.is_none() => Some(curve_of(curve, "forward")?),
        _ => None,
    };
    let quotes: Vec<CapFloorQuote> = quotes.into_iter().map(|q| q.inner).collect();
    let config = config.inner;
    let (params, report) = py
        .detach(move || {
            rust_hw::bootstrap_hull_white_sigma_schedule_to_cap_floors(
                discount.as_ref(),
                forward.as_deref(),
                &quotes,
                config,
            )
        })
        .map_err(core_to_py)?;
    Ok((
        PyHullWhiteParams::from_inner(params),
        PyCalibrationReport::from_inner(report),
    ))
}

/// Register the `finstack_quant.calibration.hull_white` namespace.
pub fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let m = crate::bindings::module_utils::new_submodule(parent, "hull_white")?;
    m.setattr(
        "__doc__",
        crate::bindings::pydoc::pydoc!("finstack_quant.calibration.hull_white", "__module__"),
    )?;
    m.add_class::<PyCapFloorCalibrationConfig>()?;
    m.add_class::<PyCapFloorQuote>()?;
    m.add_class::<PyHullWhiteCalibrationParams>()?;
    m.add_class::<PyPiecewiseSigmaCalibrationConfig>()?;
    m.add_class::<PySwaptionQuote>()?;
    m.add_function(pyo3::wrap_pyfunction!(
        bootstrap_hull_white_sigma_schedule_to_cap_floors,
        &m
    )?)?;
    m.add_function(pyo3::wrap_pyfunction!(
        calibrate_hull_white_to_cap_floors,
        &m
    )?)?;
    m.add_function(pyo3::wrap_pyfunction!(
        calibrate_hull_white_to_swaptions,
        &m
    )?)?;
    m.setattr(
        "__all__",
        PyList::new(
            py,
            [
                "CapFloorCalibrationConfig",
                "CapFloorQuote",
                "HullWhiteCalibrationParams",
                "PiecewiseSigmaCalibrationConfig",
                "SwaptionQuote",
                "bootstrap_hull_white_sigma_schedule_to_cap_floors",
                "calibrate_hull_white_to_cap_floors",
                "calibrate_hull_white_to_swaptions",
            ],
        )?,
    )?;
    crate::bindings::module_utils::attach_submodule(parent, &m)?;
    Ok(())
}
