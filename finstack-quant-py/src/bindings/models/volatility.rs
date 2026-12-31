//! Product-independent volatility model and evaluator bindings.
//!
//! SABR `convention` determines the units of the implied volatilities.
//! Normal quotes are absolute in forward units. Black quotes are relative decimals.

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{
    plot_accessor, py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use std::sync::Arc;

use crate::bindings::core::market_data::curves::{
    PyFxDeltaVolSurface, PyVolCube, PyVolCubeExpirySlice, PyVolSurface,
};
use crate::bindings::json_bridge::{py_to_serde, serde_to_py};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_models::volatility as vol;
use finstack_quant_models::volatility::VolatilityConvention;
use finstack_quant_models::volatility::local_vol::LocalVolSurface;
use finstack_quant_models::volatility::sabr::{
    SabrCalibrationOutcome, SabrCalibrator, SabrParameters, SabrSmile,
};
use finstack_quant_models::volatility::svi::{SviParams, calibrate_svi as rust_calibrate_svi};
use pyo3::prelude::*;

#[doc = pydoc!("finstack_quant.models.volatility", "SabrParameters")]
#[pyclass(
    name = "SabrParameters",
    module = "finstack_quant.models.volatility",
    frozen,
    eq,
    from_py_object
)]
#[derive(Clone, PartialEq)]
pub struct PySabrParameters {
    pub(crate) inner: SabrParameters,
}

#[pymethods]
impl PySabrParameters {
    #[doc = pydoc!("finstack_quant.models.volatility", "SabrParameters.__init__")]
    #[new]
    #[pyo3(signature = (alpha, beta, nu, rho, shift=None))]
    fn new(alpha: f64, beta: f64, nu: f64, rho: f64, shift: Option<f64>) -> PyResult<Self> {
        let inner = SabrParameters::new(alpha, beta, nu, rho, shift).map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = pydoc!("finstack_quant.models.volatility", "SabrParameters.is_shifted")]
    fn is_shifted(&self) -> bool {
        self.inner.is_shifted()
    }

    #[doc = pydoc!("finstack_quant.models.volatility", "SabrParameters.implied_vol")]
    fn implied_vol(
        &self,
        forward: f64,
        strike: f64,
        t: f64,
        convention: &Bound<'_, PyAny>,
    ) -> PyResult<f64> {
        let convention: VolatilityConvention =
            py_to_serde(convention.py(), convention, "convention")?;
        self.inner
            .implied_vol(forward, strike, t, convention)
            .map_err(core_to_py)
    }
}

serde_repr!(PySabrParameters, "SabrParameters");

py_getters!(PySabrParameters("SabrParameters", module = "finstack_quant.models.volatility") |s| {
    alpha -> f64 = s.inner.alpha();
    beta -> f64 = s.inner.beta();
    nu -> f64 = s.inner.nu();
    rho -> f64 = s.inner.rho();
    shift -> Option<f64> = s.inner.shift();
});

wire_methods!(
    PySabrParameters,
    SabrParameters,
    "SabrParameters",
    module = "finstack_quant.models.volatility"
);

#[pyclass(
    name = "SabrCalibrationOutcome",
    module = "finstack_quant.models.volatility",
    frozen,
    from_py_object
)]
#[doc = pydoc!("finstack_quant.models.volatility", "SabrCalibrationOutcome")]
#[derive(Clone)]
pub struct PySabrCalibrationOutcome {
    pub(crate) inner: SabrCalibrationOutcome,
}

serde_repr!(PySabrCalibrationOutcome, "SabrCalibrationOutcome");
wire_methods!(
    PySabrCalibrationOutcome,
    SabrCalibrationOutcome,
    "SabrCalibrationOutcome",
    module = "finstack_quant.models.volatility"
);

py_getters!(PySabrCalibrationOutcome("SabrCalibrationOutcome", module = "finstack_quant.models.volatility") |s| {
    parameters -> PySabrParameters = PySabrParameters { inner: s.inner.parameters.clone() };
    total_iterations -> Option<usize> = s.inner.total_iterations;
    winning_iterations -> usize = s.inner.winning_iterations;
    residual_evaluations -> usize = s.inner.residual_evaluations;
    winning_start -> [f64; 3] = s.inner.winning_start;
    quote_errors -> Vec<f64> = s.inner.quote_errors.clone();
    max_abs_quote_error -> f64 = s.inner.max_abs_quote_error;
    winning_index -> usize = s.inner.winning_index;
    accepted_steps -> usize = s.inner.accepted_steps;
    termination -> String = s.inner.termination.clone();
    jacobian_evaluations -> usize = s.inner.jacobian_evaluations;
    pin_solves -> usize = s.inner.pin_solves;
    atm_evaluations -> usize = s.inner.atm_evaluations;
    candidate_reprices -> usize = s.inner.candidate_reprices;
    weighted_norm -> f64 = s.inner.weighted_norm;
    rejections -> Vec<String> = s.inner.rejections.clone();
});

serde_getters!(
    PySabrCalibrationOutcome(
        "SabrCalibrationOutcome",
        module = "finstack_quant.models.volatility"
    ) | s
        | {
            controls = &s.inner.controls;
            request = &s.inner.request;
        }
);
#[doc = pydoc!("finstack_quant.models.volatility", "SabrSmile")]
#[pyclass(
    name = "SabrSmile",
    module = "finstack_quant.models.volatility",
    frozen
)]
pub struct PySabrSmile {
    inner: SabrSmile,
}

#[pymethods]
impl PySabrSmile {
    #[doc = pydoc!("finstack_quant.models.volatility", "SabrSmile.__init__")]
    #[new]
    fn new(
        params: PySabrParameters,
        forward: f64,
        t: f64,
        convention: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        let convention: VolatilityConvention =
            py_to_serde(convention.py(), convention, "convention")?;
        Ok(Self {
            inner: SabrSmile::new(params.inner, forward, t, convention).map_err(core_to_py)?,
        })
    }

    #[doc = pydoc!("finstack_quant.models.volatility", "SabrSmile.atm_vol")]
    fn atm_vol(&self) -> PyResult<f64> {
        self.inner.atm_vol().map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.volatility", "SabrSmile.implied_vol")]
    fn implied_vol(&self, strike: f64) -> PyResult<f64> {
        self.inner.implied_vol(strike).map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.volatility", "SabrSmile.generate_smile")]
    fn generate_smile(&self, strikes: Vec<f64>) -> PyResult<Vec<f64>> {
        self.inner.generate_smile(&strikes).map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.volatility", "SabrSmile.validate_no_arbitrage")]
    #[pyo3(signature = (strikes, price_abs_tol))]
    fn validate_no_arbitrage(
        &self,
        strikes: Vec<f64>,
        price_abs_tol: f64,
    ) -> PyResult<super::volatility_arbitrage::PyArbitrageReport> {
        self.inner
            .validate_no_arbitrage(&strikes, price_abs_tol)
            .map(|inner| super::volatility_arbitrage::PyArbitrageReport { inner })
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.volatility", "SabrSmile.strike_from_atm_delta")]
    fn strike_from_atm_delta(
        &self,
        delta: f64,
        is_call: bool,
        delta_rel_tol: f64,
    ) -> PyResult<f64> {
        self.inner
            .strike_from_atm_delta(delta, is_call, delta_rel_tol)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.volatility", "SabrSmile.repair_arbitrage")]
    fn repair_arbitrage<'py>(
        &self,
        py: Python<'py>,
        strikes: Vec<f64>,
        price_abs_tol: f64,
        max_abs_reduction: f64,
        controls: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let controls = py_to_serde(py, controls, "controls")?;
        let result = py
            .detach(|| {
                self.inner
                    .repair_arbitrage(&strikes, price_abs_tol, max_abs_reduction, &controls)
            })
            .map_err(core_to_py)?;
        crate::bindings::json_bridge::serde_to_py(py, &result)
    }

    fn __repr__(&self) -> String {
        let p = self.inner.parameters();
        let shift_repr = match p.shift() {
            Some(s) => format!(", shift={s}"),
            None => String::new(),
        };
        format!(
            "SabrSmile(forward={}, t={}, convention={:?}, alpha={}, beta={}, nu={}, rho={}{})",
            self.inner.forward(),
            self.inner.time_to_expiry(),
            self.inner.convention(),
            p.alpha(),
            p.beta(),
            p.nu(),
            p.rho(),
            shift_repr
        )
    }
}

tabular_methods!(
    PySabrSmile,
    "SabrSmile",
    module = "finstack_quant.models.volatility",
    builder = sabr_smile_table,
    required_arg = (strikes: Vec<f64>)
);

plot_accessor!(
    PySabrSmile,
    "SabrSmile",
    module = "finstack_quant.models.volatility"
);

py_getters!(PySabrSmile("SabrSmile", module = "finstack_quant.models.volatility") |s| {
    forward -> f64 = s.inner.forward();
    time_to_expiry -> f64 = s.inner.time_to_expiry();
});

impl PySabrSmile {
    fn sabr_smile_table(&self, strikes: Vec<f64>) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table(&strikes).map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

#[doc = pydoc!("finstack_quant.models.volatility", "SabrCalibrator")]
#[pyclass(
    name = "SabrCalibrator",
    module = "finstack_quant.models.volatility",
    frozen
)]
pub struct PySabrCalibrator {
    inner: SabrCalibrator,
}

#[pymethods]
impl PySabrCalibrator {
    fn __repr__(&self) -> String {
        format!("{:?}", self.inner)
    }

    #[doc = pydoc!("finstack_quant.models.volatility", "SabrCalibrator.__init__")]
    #[new]
    fn new(controls: &Bound<'_, PyAny>) -> PyResult<Self> {
        Ok(Self {
            inner: SabrCalibrator::new(py_to_serde(controls.py(), controls, "controls")?)
                .map_err(core_to_py)?,
        })
    }
    #[doc = pydoc!("finstack_quant.models.volatility", "SabrCalibrator.calibrate")]
    fn calibrate(&self, request: &Bound<'_, PyAny>) -> PyResult<PySabrCalibrationOutcome> {
        let r = py_to_serde(request.py(), request, "request")?;
        request
            .py()
            .detach(|| self.inner.calibrate(&r))
            .map(|inner| PySabrCalibrationOutcome { inner })
            .map_err(core_to_py)
    }
}

#[doc = pydoc!("finstack_quant.models.volatility", "get_surface_vol")]
#[pyfunction]
fn get_surface_vol(surface: &PyVolSurface, expiry: f64, strike: f64) -> PyResult<f64> {
    vol::get_surface_vol(&surface.inner, expiry, strike).map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models.volatility", "get_surface_vol_clamped")]
#[pyfunction]
fn get_surface_vol_clamped(surface: &PyVolSurface, expiry: f64, strike: f64) -> PyResult<f64> {
    vol::get_surface_vol_clamped(&surface.inner, expiry, strike).map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models.volatility", "get_cube_vol")]
#[pyfunction]
fn get_cube_vol(
    py: Python<'_>,
    cube: &PyVolCube,
    expiry: f64,
    tenor: f64,
    strike: f64,
    convention: &Bound<'_, PyAny>,
) -> PyResult<f64> {
    let convention = py_to_serde(py, convention, "convention")?;
    vol::get_cube_vol(&cube.inner, expiry, tenor, strike, convention).map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models.volatility", "get_cube_vol_clamped")]
#[pyfunction]
fn get_cube_vol_clamped(
    py: Python<'_>,
    cube: &PyVolCube,
    expiry: f64,
    tenor: f64,
    strike: f64,
    convention: &Bound<'_, PyAny>,
) -> PyResult<f64> {
    let convention = py_to_serde(py, convention, "convention")?;
    vol::get_cube_vol_clamped(&cube.inner, expiry, tenor, strike, convention).map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models.volatility", "materialize_cube_tenor_slice")]
#[pyfunction]
fn materialize_cube_tenor_slice(
    py: Python<'_>,
    cube: &PyVolCube,
    tenor: f64,
    strikes: Vec<f64>,
    convention: &Bound<'_, PyAny>,
    interpolation_mode: &str,
    output_id: &str,
) -> PyResult<PyVolSurface> {
    let convention = py_to_serde(py, convention, "convention")?;
    let mode = crate::bindings::extract::parse_label(interpolation_mode, "interpolation_mode")?;
    py.detach(|| {
        vol::materialize_cube_tenor_slice(&cube.inner, tenor, &strikes, convention, mode, output_id)
    })
    .map(|surface| PyVolSurface::from_inner(Arc::new(surface)))
    .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models.volatility", "materialize_cube_expiry_slice")]
#[pyfunction]
fn materialize_cube_expiry_slice(
    py: Python<'_>,
    cube: &PyVolCube,
    expiry: f64,
    strikes: Vec<f64>,
    convention: &Bound<'_, PyAny>,
    interpolation_mode: &str,
    output_id: &str,
) -> PyResult<PyVolCubeExpirySlice> {
    let convention = py_to_serde(py, convention, "convention")?;
    let mode = crate::bindings::extract::parse_label(interpolation_mode, "interpolation_mode")?;
    py.detach(|| {
        vol::materialize_cube_expiry_slice(
            &cube.inner,
            expiry,
            &strikes,
            convention,
            mode,
            output_id,
        )
    })
    .map(|surface| PyVolCubeExpirySlice::from_inner(Arc::new(surface)))
    .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models.volatility", "get_cube_expiry_slice_vol")]
#[pyfunction]
fn get_cube_expiry_slice_vol(
    slice: &PyVolCubeExpirySlice,
    tenor: f64,
    strike: f64,
) -> PyResult<f64> {
    vol::get_cube_expiry_slice_vol(&slice.inner, tenor, strike).map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models.volatility", "get_cube_expiry_slice_vol_clamped")]
#[pyfunction]
fn get_cube_expiry_slice_vol_clamped(
    slice: &PyVolCubeExpirySlice,
    tenor: f64,
    strike: f64,
) -> PyResult<f64> {
    vol::get_cube_expiry_slice_vol_clamped(&slice.inner, tenor, strike).map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models.volatility", "get_fx_delta_pillar_vols")]
#[pyfunction]
fn get_fx_delta_pillar_vols<'py>(
    py: Python<'py>,
    surface: &PyFxDeltaVolSurface,
    expiry_index: usize,
) -> PyResult<Bound<'py, PyAny>> {
    let vols = vol::get_fx_delta_pillar_vols(&surface.inner, expiry_index).map_err(core_to_py)?;
    serde_to_py(py, &vols)
}

#[doc = pydoc!("finstack_quant.models.volatility", "get_fx_delta_vol")]
#[pyfunction]
fn get_fx_delta_vol<'py>(
    surface: &PyFxDeltaVolSurface,
    expiry: f64,
    strike: f64,
    forward: f64,
    boundary: &Bound<'py, PyAny>,
    delta_rel_tol: f64,
) -> PyResult<Bound<'py, PyAny>> {
    let py = boundary.py();
    let boundary = py_to_serde(boundary.py(), boundary, "boundary")?;
    let quote = vol::get_fx_delta_vol(
        &surface.inner,
        expiry,
        strike,
        forward,
        boundary,
        delta_rel_tol,
    )
    .map_err(core_to_py)?;
    serde_to_py(py, &quote)
}

#[doc = pydoc!("finstack_quant.models.volatility", "materialize_fx_delta_surface")]
#[pyfunction]
fn materialize_fx_delta_surface(
    py: Python<'_>,
    surface: &PyFxDeltaVolSurface,
    delivery_forwards: Vec<f64>,
    interpolation_mode: &str,
    output_id: &str,
    delta_rel_tol: f64,
) -> PyResult<PyVolSurface> {
    let mode = crate::bindings::extract::parse_label(interpolation_mode, "interpolation_mode")?;
    py.detach(|| {
        vol::materialize_fx_delta_surface(
            &surface.inner,
            &delivery_forwards,
            mode,
            output_id,
            delta_rel_tol,
        )
    })
    .map(|surface| PyVolSurface::from_inner(Arc::new(surface)))
    .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models.volatility", "delta_to_strike")]
#[pyfunction]
fn delta_to_strike(
    is_call: bool,
    delta_abs: f64,
    forward: f64,
    vol: f64,
    expiry: f64,
    delta_rel_tol: f64,
) -> PyResult<f64> {
    vol::delta_to_strike(is_call, delta_abs, forward, vol, expiry, delta_rel_tol)
        .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models.volatility", "strike_to_delta")]
#[pyfunction]
fn strike_to_delta(
    is_call: bool,
    strike: f64,
    forward: f64,
    vol: f64,
    expiry: f64,
) -> PyResult<f64> {
    vol::strike_to_delta(is_call, strike, forward, vol, expiry).map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models.volatility", "convert_atm_volatility")]
#[pyfunction]
#[pyo3(signature = (vol, from_convention, to_convention, forward_rate, time_to_expiry, price_abs_tol, price_rel_tol))]
fn convert_atm_volatility(
    vol: f64,
    from_convention: &Bound<'_, PyAny>,
    to_convention: &Bound<'_, PyAny>,
    forward_rate: f64,
    time_to_expiry: f64,
    price_abs_tol: f64,
    price_rel_tol: f64,
) -> PyResult<f64> {
    let py = from_convention.py();
    let from: VolatilityConvention = py_to_serde(py, from_convention, "from_convention")?;
    let to: VolatilityConvention = py_to_serde(py, to_convention, "to_convention")?;
    vol::convert_atm_volatility(
        vol,
        from,
        to,
        forward_rate,
        time_to_expiry,
        price_abs_tol,
        price_rel_tol,
    )
    .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models.volatility", "SviParams")]
#[pyclass(
    name = "SviParams",
    module = "finstack_quant.models.volatility",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub struct PySviParams {
    pub(crate) inner: SviParams,
}

#[pymethods]
impl PySviParams {
    #[doc = pydoc!("finstack_quant.models.volatility", "SviParams.__init__")]
    #[new]
    #[pyo3(signature = (a, b, rho, m, sigma))]
    fn new(a: f64, b: f64, rho: f64, m: f64, sigma: f64) -> PyResult<Self> {
        SviParams::new(a, b, rho, m, sigma)
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.volatility", "SviParams.total_variance")]
    fn total_variance(&self, k: f64) -> PyResult<f64> {
        self.inner.total_variance(k).map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.volatility", "SviParams.implied_vol")]
    fn implied_vol(&self, k: f64, t: f64) -> PyResult<f64> {
        self.inner.implied_vol(k, t).map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.volatility", "SviParams.durrleman_g")]
    fn durrleman_g(&self, k: f64) -> PyResult<f64> {
        self.inner.durrleman_g(k).map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.volatility", "SviParams.smile_table")]
    #[pyo3(text_signature = "($self, strikes, forward, t)")]
    fn smile_table(
        &self,
        strikes: Vec<f64>,
        forward: f64,
        t: f64,
    ) -> PyResult<crate::bindings::core::table::PyArrowTable> {
        crate::bindings::core::table::PyArrowTable::from_envelope(
            &self
                .inner
                .smile_table(&strikes, forward, t)
                .map_err(core_to_py)?,
        )
    }
}

serde_repr!(PySviParams, "SviParams");

py_getters!(PySviParams("SviParams", module = "finstack_quant.models.volatility") |s| {
    a -> f64 = s.inner.a();
    b -> f64 = s.inner.b();
    rho -> f64 = s.inner.rho();
    m -> f64 = s.inner.m();
    sigma -> f64 = s.inner.sigma();
});

wire_methods!(
    PySviParams,
    SviParams,
    "SviParams",
    module = "finstack_quant.models.volatility"
);

#[doc = pydoc!("finstack_quant.models.volatility", "LocalVolSurface")]
#[pyclass(
    name = "LocalVolSurface",
    module = "finstack_quant.models.volatility",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub struct PyLocalVolSurface {
    pub(crate) inner: LocalVolSurface,
}

#[pymethods]
impl PyLocalVolSurface {
    #[doc = pydoc!("finstack_quant.models.volatility", "LocalVolSurface.__init__")]
    #[new]
    #[pyo3(signature = (expiries, strikes, local_vols))]
    fn new(expiries: Vec<f64>, strikes: Vec<f64>, local_vols: Vec<f64>) -> PyResult<Self> {
        LocalVolSurface::new(expiries, strikes, local_vols)
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.volatility", "LocalVolSurface.calibrate")]
    #[staticmethod]
    #[pyo3(signature = (surface, spot, forwards, discount_factors, premium_tolerance))]
    fn calibrate(
        py: Python<'_>,
        surface: &PyVolSurface,
        spot: f64,
        forwards: Vec<f64>,
        discount_factors: Vec<f64>,
        premium_tolerance: f64,
    ) -> PyResult<Self> {
        py.detach(|| {
            LocalVolSurface::calibrate(
                &surface.inner,
                spot,
                &forwards,
                &discount_factors,
                premium_tolerance,
            )
        })
        .map(|inner| Self { inner })
        .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.volatility", "LocalVolSurface.from_implied_vol")]
    #[staticmethod]
    #[pyo3(signature = (surface, forwards, wing_policy, region, sigma_strikes))]
    fn from_implied_vol(
        py: Python<'_>,
        surface: &PyVolSurface,
        forwards: Vec<f64>,
        wing_policy: &Bound<'_, PyAny>,
        region: Option<[usize; 4]>,
        sigma_strikes: Option<f64>,
    ) -> PyResult<Self> {
        let wing_policy = py_to_serde(py, wing_policy, "wing_policy")?;
        py.detach(|| {
            LocalVolSurface::from_implied_vol(
                &surface.inner,
                &forwards,
                wing_policy,
                region,
                sigma_strikes,
            )
        })
        .map(|inner| Self { inner })
        .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.volatility", "LocalVolSurface.value")]
    #[pyo3(signature = (expiry, strike, boundary))]
    fn value(&self, expiry: f64, strike: f64, boundary: &Bound<'_, PyAny>) -> PyResult<f64> {
        let boundary = py_to_serde(boundary.py(), boundary, "boundary")?;
        self.inner
            .value(expiry, strike, boundary)
            .map_err(core_to_py)
    }

    fn __repr__(&self) -> String {
        let (expiries, strikes) = self.inner.grid_shape();
        format!("LocalVolSurface(expiries={expiries}, strikes={strikes})")
    }
}

py_getters!(PyLocalVolSurface("LocalVolSurface", module = "finstack_quant.models.volatility") |s| {
    expiries -> Vec<f64> = s.inner.expiries().to_vec();
    strikes -> Vec<f64> = s.inner.strikes().to_vec();
    local_vols -> Vec<f64> = s.inner.local_vols().to_vec();
    grid_shape -> (usize, usize) = s.inner.grid_shape();
});

serde_getters!(
    PyLocalVolSurface(
        "LocalVolSurface",
        module = "finstack_quant.models.volatility"
    ) | s
        | {
            kind = &s.inner.kind();
        }
);

tabular_methods!(
    PyLocalVolSurface,
    "LocalVolSurface",
    module = "finstack_quant.models.volatility",
    table = to_table
);
wire_methods!(
    PyLocalVolSurface,
    LocalVolSurface,
    "LocalVolSurface",
    module = "finstack_quant.models.volatility"
);

#[doc = pydoc!("finstack_quant.models.volatility", "calibrate_svi")]
#[pyfunction]
#[pyo3(signature = (strikes, vols, forward, expiry, max_vol_error,controls))]
fn calibrate_svi<'py>(
    py: Python<'py>,
    strikes: Vec<f64>,
    vols: Vec<f64>,
    forward: f64,
    expiry: f64,
    max_vol_error: f64,
    controls: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let controls = py_to_serde(py, controls, "controls")?;
    let fit = py
        .detach(move || {
            rust_calibrate_svi(&strikes, &vols, forward, expiry, max_vol_error, &controls)
        })
        .map_err(core_to_py)?;
    crate::bindings::json_bridge::serde_to_py(py, &fit)
}

/// Register the volatility submodule under `finstack_quant.models`.
pub fn register(parent: &Bound<'_, PyModule>) -> PyResult<()> {
    crate::bindings::module_utils::register_submodule(
        parent,
        "volatility",
        pydoc!("finstack_quant.models.volatility", "__module__"),
        &[
            "ArbitrageReport",
            "LocalVolSurface",
            "SabrCalibrationOutcome",
            "SabrCalibrator",
            "SabrParameters",
            "SabrSmile",
            "SviParams",
            "calibrate_svi",
            "check_surface",
            "convert_atm_volatility",
            "delta_to_strike",
            "get_cube_expiry_slice_vol",
            "get_cube_expiry_slice_vol_clamped",
            "get_cube_vol",
            "get_cube_vol_clamped",
            "get_fx_delta_pillar_vols",
            "get_fx_delta_vol",
            "get_surface_vol",
            "get_surface_vol_clamped",
            "materialize_cube_expiry_slice",
            "materialize_cube_tenor_slice",
            "materialize_fx_delta_surface",
            "strike_to_delta",
        ],
        |m| {
            m.add_class::<PySabrParameters>()?;
            m.add_class::<PySabrSmile>()?;
            m.add_class::<PySabrCalibrator>()?;
            m.add_class::<PySabrCalibrationOutcome>()?;
            m.add_class::<PySviParams>()?;
            m.add_class::<PyLocalVolSurface>()?;
            m.add_function(wrap_pyfunction!(calibrate_svi, m)?)?;
            m.add_function(wrap_pyfunction!(convert_atm_volatility, m)?)?;
            m.add_function(wrap_pyfunction!(get_surface_vol, m)?)?;
            m.add_function(wrap_pyfunction!(get_surface_vol_clamped, m)?)?;
            m.add_function(wrap_pyfunction!(get_cube_expiry_slice_vol, m)?)?;
            m.add_function(wrap_pyfunction!(get_cube_expiry_slice_vol_clamped, m)?)?;
            m.add_function(wrap_pyfunction!(get_cube_vol, m)?)?;
            m.add_function(wrap_pyfunction!(get_cube_vol_clamped, m)?)?;
            m.add_function(wrap_pyfunction!(materialize_cube_tenor_slice, m)?)?;
            m.add_function(wrap_pyfunction!(materialize_cube_expiry_slice, m)?)?;
            m.add_function(wrap_pyfunction!(get_fx_delta_pillar_vols, m)?)?;
            m.add_function(wrap_pyfunction!(get_fx_delta_vol, m)?)?;
            m.add_function(wrap_pyfunction!(materialize_fx_delta_surface, m)?)?;
            m.add_function(wrap_pyfunction!(delta_to_strike, m)?)?;
            m.add_function(wrap_pyfunction!(strike_to_delta, m)?)?;
            super::volatility_arbitrage::register(m)?;
            Ok(())
        },
    )
}
