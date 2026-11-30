//! Python bindings for the `finstack-quant-models::liquidity` submodule.
//!
//! Exposes market microstructure liquidity modeling: spread estimation
//! (Roll, Amihud), liquidity-adjusted VaR (Bangia et al.), market impact
//! (Almgren-Chriss, Kyle) and tier classification.
//!
//! Series inputs are plain `Vec<f64>` so callers can pass numpy arrays or
//! lists directly. Results are typed wrappers over the canonical Rust structs
//! (`LvarBangiaScalar`, `ImpactEstimate`, `ExecutionTrajectory`) with JSON,
//! pickle and pandas exits.

use crate::bindings::core::table::{PyArrowTable, PyLabeledSeries};
use crate::bindings::macros::{py_getters, serde_repr, tabular_methods, wire_methods};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_models::liquidity::{
    self, AlmgrenChrissModel, ExecutionTrajectory, ImpactEstimate, KyleLambdaModel,
    LiquidityProfile, LvarBangiaScalar, TradeParams,
};
use pyo3::prelude::*;
use pyo3::types::PyType;

#[doc = pydoc!("finstack_quant.models.liquidity", "LiquidityProfile")]
#[pyclass(
    name = "LiquidityProfile",
    module = "finstack_quant.models.liquidity",
    frozen,
    eq,
    from_py_object
)]
#[derive(Clone, Debug, PartialEq)]
pub struct PyLiquidityProfile {
    pub(crate) inner: LiquidityProfile,
}

impl PyLiquidityProfile {
    pub(crate) fn from_inner(inner: LiquidityProfile) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyLiquidityProfile {
    #[new]
    #[pyo3(
        signature = (**fields),
        text_signature = "(*, instrument_id, mid, bid, ask, avg_daily_volume, avg_trade_size, spread_volatility, spread_volatility_kind='relative', observation_days=20)"
    )]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, pyo3::types::PyDict>>) -> PyResult<Self> {
        let inner: LiquidityProfile =
            crate::bindings::json_bridge::fields_from_py(py, fields, "LiquidityProfile")?;
        Ok(Self { inner })
    }
}

serde_repr!(PyLiquidityProfile, "LiquidityProfile");

py_getters!(PyLiquidityProfile("LiquidityProfile", module = "finstack_quant.models.liquidity") |s| {
    instrument_id -> String = s.inner.instrument_id.clone();
    mid -> f64 = s.inner.mid;
    bid -> f64 = s.inner.bid;
    ask -> f64 = s.inner.ask;
    avg_daily_volume -> f64 = s.inner.avg_daily_volume;
    avg_trade_size -> f64 = s.inner.avg_trade_size;
    spread_volatility -> f64 = s.inner.spread_volatility;
    spread_volatility_kind -> PyResult<String> = crate::bindings::extract::label(&s.inner.spread_volatility_kind);
    observation_days -> u32 = s.inner.observation_days;
    spread -> f64 = s.inner.spread();
    relative_spread -> f64 = s.inner.relative_spread();
    half_spread -> f64 = s.inner.half_spread();
    relative_spread_volatility -> f64 = s.inner.relative_spread_volatility();
});

wire_methods!(
    PyLiquidityProfile,
    LiquidityProfile,
    "LiquidityProfile",
    module = "finstack_quant.models.liquidity"
);

#[doc = pydoc!("finstack_quant.models.liquidity", "TradeParams")]
#[pyclass(
    name = "TradeParams",
    module = "finstack_quant.models.liquidity",
    frozen,
    from_py_object
)]
#[derive(Clone, Debug)]
pub struct PyTradeParams {
    pub(crate) inner: TradeParams,
}

#[pymethods]
impl PyTradeParams {
    #[new]
    #[pyo3(signature = (quantity, horizon_days, daily_volatility, profile, risk_aversion = None, reference_price = None))]
    #[pyo3(
        text_signature = "(quantity, horizon_days, daily_volatility, profile, risk_aversion=None, reference_price=None)"
    )]
    fn new(
        quantity: f64,
        horizon_days: f64,
        daily_volatility: f64,
        profile: PyLiquidityProfile,
        risk_aversion: Option<f64>,
        reference_price: Option<f64>,
    ) -> Self {
        Self {
            inner: TradeParams {
                quantity,
                horizon_days,
                daily_volatility,
                profile: profile.inner,
                risk_aversion,
                reference_price,
            },
        }
    }
}

serde_repr!(PyTradeParams, "TradeParams");

py_getters!(PyTradeParams("TradeParams", module = "finstack_quant.models.liquidity") |s| {
    quantity -> f64 = s.inner.quantity;
    horizon_days -> f64 = s.inner.horizon_days;
    daily_volatility -> f64 = s.inner.daily_volatility;
    profile -> PyLiquidityProfile = PyLiquidityProfile::from_inner(s.inner.profile.clone());
    risk_aversion -> Option<f64> = s.inner.risk_aversion;
    reference_price -> Option<f64> = s.inner.reference_price;
    effective_reference_price -> f64 = s.inner.effective_reference_price();
});

wire_methods!(
    PyTradeParams,
    TradeParams,
    "TradeParams",
    module = "finstack_quant.models.liquidity"
);

#[doc = pydoc!("finstack_quant.models.liquidity", "ImpactEstimate")]
#[pyclass(
    name = "ImpactEstimate",
    module = "finstack_quant.models.liquidity",
    frozen,
    eq,
    skip_from_py_object
)]
#[derive(Clone, Debug, PartialEq)]
pub struct PyImpactEstimate {
    pub(crate) inner: ImpactEstimate,
}

impl PyImpactEstimate {
    pub(crate) fn from_inner(inner: ImpactEstimate) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyImpactEstimate {
    #[doc = pydoc!("finstack_quant.models.liquidity", "ImpactEstimate.to_series")]
    fn to_series(&self) -> PyResult<PyLabeledSeries> {
        let table = self.inner.to_series_table().map_err(core_to_py)?;
        PyLabeledSeries::from_envelope(&table)
    }
}

serde_repr!(PyImpactEstimate, "ImpactEstimate");

py_getters!(PyImpactEstimate("ImpactEstimate", module = "finstack_quant.models.liquidity") |s| {
    permanent_impact -> f64 = s.inner.permanent_impact;
    temporary_impact -> f64 = s.inner.temporary_impact;
    total_cost -> f64 = s.inner.total_cost;
    cost_bp -> f64 = s.inner.cost_bp;
    execution_risk -> f64 = s.inner.execution_risk;
});

impl PyImpactEstimate {
    fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyImpactEstimate,
    "ImpactEstimate",
    module = "finstack_quant.models.liquidity"
);
wire_methods!(
    PyImpactEstimate,
    ImpactEstimate,
    "ImpactEstimate",
    module = "finstack_quant.models.liquidity"
);

#[doc = pydoc!("finstack_quant.models.liquidity", "ExecutionTrajectory")]
#[pyclass(
    name = "ExecutionTrajectory",
    module = "finstack_quant.models.liquidity",
    frozen,
    skip_from_py_object
)]
#[derive(Clone, Debug)]
pub struct PyExecutionTrajectory {
    pub(crate) inner: ExecutionTrajectory,
}

impl PyExecutionTrajectory {
    pub(crate) fn from_inner(inner: ExecutionTrajectory) -> Self {
        Self { inner }
    }
}

serde_repr!(PyExecutionTrajectory, "ExecutionTrajectory");

py_getters!(PyExecutionTrajectory("ExecutionTrajectory", module = "finstack_quant.models.liquidity") |s| {
    quantities -> Vec<f64> = s.inner.quantities.clone();
    remaining -> Vec<f64> = s.inner.remaining.clone();
    time_points -> Vec<f64> = s.inner.time_points.clone();
    expected_cost -> f64 = s.inner.expected_cost;
    cost_variance -> f64 = s.inner.cost_variance;
});

impl PyExecutionTrajectory {
    fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyExecutionTrajectory,
    "ExecutionTrajectory",
    module = "finstack_quant.models.liquidity"
);
wire_methods!(
    PyExecutionTrajectory,
    ExecutionTrajectory,
    "ExecutionTrajectory",
    module = "finstack_quant.models.liquidity"
);

#[doc = pydoc!("finstack_quant.models.liquidity", "LvarBangiaScalar")]
#[pyclass(
    name = "LvarBangiaScalar",
    module = "finstack_quant.models.liquidity",
    frozen,
    eq,
    skip_from_py_object
)]
#[derive(Clone, Debug, PartialEq)]
pub struct PyLvarBangiaScalar {
    pub(crate) inner: LvarBangiaScalar,
}

impl PyLvarBangiaScalar {
    pub(crate) fn from_inner(inner: LvarBangiaScalar) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyLvarBangiaScalar {
    #[doc = pydoc!("finstack_quant.models.liquidity", "LvarBangiaScalar.to_series")]
    fn to_series(&self) -> PyResult<PyLabeledSeries> {
        let table = self.inner.to_series_table().map_err(core_to_py)?;
        PyLabeledSeries::from_envelope(&table)
    }
}

serde_repr!(PyLvarBangiaScalar, "LvarBangiaScalar");

py_getters!(PyLvarBangiaScalar("LvarBangiaScalar", module = "finstack_quant.models.liquidity") |s| {
    var -> f64 = s.inner.var;
    spread_cost -> f64 = s.inner.spread_cost;
    lvar -> f64 = s.inner.lvar;
    lvar_ratio -> f64 = s.inner.lvar_ratio;
});

impl PyLvarBangiaScalar {
    fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyLvarBangiaScalar,
    "LvarBangiaScalar",
    module = "finstack_quant.models.liquidity"
);
wire_methods!(
    PyLvarBangiaScalar,
    LvarBangiaScalar,
    "LvarBangiaScalar",
    module = "finstack_quant.models.liquidity"
);

#[doc = pydoc!("finstack_quant.models.liquidity", "AlmgrenChrissModel")]
#[pyclass(
    name = "AlmgrenChrissModel",
    module = "finstack_quant.models.liquidity",
    frozen,
    eq,
    from_py_object
)]
#[derive(Clone, Debug, PartialEq)]
pub struct PyAlmgrenChrissModel {
    pub(crate) inner: AlmgrenChrissModel,
}

impl PyAlmgrenChrissModel {
    pub(crate) fn from_inner(inner: AlmgrenChrissModel) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyAlmgrenChrissModel {
    #[new]
    #[pyo3(text_signature = "(gamma, eta, delta)")]
    fn new(gamma: f64, eta: f64, delta: f64) -> PyResult<Self> {
        AlmgrenChrissModel::new(gamma, eta, delta)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.liquidity", "AlmgrenChrissModel.from_profile")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, profile, daily_volatility)")]
    fn from_profile(
        _cls: &Bound<'_, PyType>,
        profile: PyLiquidityProfile,
        daily_volatility: f64,
    ) -> PyResult<Self> {
        AlmgrenChrissModel::from_profile(&profile.inner, daily_volatility)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.liquidity", "AlmgrenChrissModel.estimate_cost")]
    #[pyo3(text_signature = "($self, params)")]
    fn estimate_cost(&self, py: Python<'_>, params: PyTradeParams) -> PyResult<PyImpactEstimate> {
        py.detach(|| self.inner.estimate_cost(&params.inner))
            .map(PyImpactEstimate::from_inner)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.liquidity", "AlmgrenChrissModel.optimal_trajectory")]
    #[pyo3(text_signature = "($self, params, num_buckets)")]
    fn optimal_trajectory(
        &self,
        py: Python<'_>,
        params: PyTradeParams,
        num_buckets: usize,
    ) -> PyResult<PyExecutionTrajectory> {
        py.detach(|| self.inner.optimal_trajectory(&params.inner, num_buckets))
            .map(PyExecutionTrajectory::from_inner)
            .map_err(core_to_py)
    }
}

serde_repr!(PyAlmgrenChrissModel, "AlmgrenChrissModel");

py_getters!(PyAlmgrenChrissModel("AlmgrenChrissModel", module = "finstack_quant.models.liquidity") |s| {
    gamma -> f64 = s.inner.gamma();
    eta -> f64 = s.inner.eta();
    delta -> f64 = s.inner.delta();
});

wire_methods!(
    PyAlmgrenChrissModel,
    AlmgrenChrissModel,
    "AlmgrenChrissModel",
    module = "finstack_quant.models.liquidity"
);

#[doc = pydoc!("finstack_quant.models.liquidity", "KyleLambdaModel")]
#[pyclass(
    name = "KyleLambdaModel",
    module = "finstack_quant.models.liquidity",
    frozen,
    eq,
    from_py_object
)]
#[derive(Clone, Debug, PartialEq)]
pub struct PyKyleLambdaModel {
    pub(crate) inner: KyleLambdaModel,
}

impl PyKyleLambdaModel {
    pub(crate) fn from_inner(inner: KyleLambdaModel) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyKyleLambdaModel {
    #[new]
    #[pyo3(text_signature = "(lambda_)")]
    fn new(lambda_: f64) -> PyResult<Self> {
        KyleLambdaModel::new(lambda_)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.liquidity", "KyleLambdaModel.from_amihud")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, amihud_ratio, reference_price)")]
    fn from_amihud(
        _cls: &Bound<'_, PyType>,
        amihud_ratio: f64,
        reference_price: f64,
    ) -> PyResult<Self> {
        KyleLambdaModel::from_amihud(amihud_ratio, reference_price)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.liquidity", "KyleLambdaModel.estimate_cost")]
    #[pyo3(text_signature = "($self, params)")]
    fn estimate_cost(&self, py: Python<'_>, params: PyTradeParams) -> PyResult<PyImpactEstimate> {
        py.detach(|| self.inner.estimate_cost(&params.inner))
            .map(PyImpactEstimate::from_inner)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.liquidity", "KyleLambdaModel.optimal_trajectory")]
    #[pyo3(text_signature = "($self, params, num_buckets)")]
    fn optimal_trajectory(
        &self,
        py: Python<'_>,
        params: PyTradeParams,
        num_buckets: usize,
    ) -> PyResult<PyExecutionTrajectory> {
        py.detach(|| self.inner.optimal_trajectory(&params.inner, num_buckets))
            .map(PyExecutionTrajectory::from_inner)
            .map_err(core_to_py)
    }
}

serde_repr!(PyKyleLambdaModel, "KyleLambdaModel");

py_getters!(PyKyleLambdaModel("KyleLambdaModel", module = "finstack_quant.models.liquidity") |s| {
    lambda_ -> f64 = s.inner.lambda();
});

wire_methods!(
    PyKyleLambdaModel,
    KyleLambdaModel,
    "KyleLambdaModel",
    module = "finstack_quant.models.liquidity"
);

#[doc = pydoc!("finstack_quant.models.liquidity", "roll_effective_spread")]
#[pyfunction]
fn roll_effective_spread(py: Python<'_>, returns: Vec<f64>) -> Option<f64> {
    py.detach(move || liquidity::roll_effective_spread(&returns))
}

#[doc = pydoc!("finstack_quant.models.liquidity", "amihud_illiquidity")]
#[pyfunction]
fn amihud_illiquidity(py: Python<'_>, returns: Vec<f64>, volumes: Vec<f64>) -> Option<f64> {
    py.detach(move || liquidity::amihud_illiquidity(&returns, &volumes))
}

#[doc = pydoc!("finstack_quant.models.liquidity", "days_to_liquidate")]
#[pyfunction]
fn days_to_liquidate(position_quantity: f64, adv: f64, participation_rate: f64) -> f64 {
    liquidity::days_to_liquidate(position_quantity, adv, participation_rate)
}

#[doc = pydoc!("finstack_quant.models.liquidity", "liquidity_tier")]
#[pyfunction]
#[pyo3(signature = (days_to_liquidate, thresholds = None))]
#[pyo3(text_signature = "(days_to_liquidate, thresholds=None)")]
fn liquidity_tier(days_to_liquidate: f64, thresholds: Option<[f64; 4]>) -> PyResult<String> {
    let tier = liquidity::liquidity_tier(days_to_liquidate, thresholds).map_err(core_to_py)?;
    crate::bindings::extract::label(&tier)
}

#[doc = pydoc!("finstack_quant.models.liquidity", "lvar_bangia")]
#[pyfunction]
#[pyo3(signature = (var, spread_mean, spread_vol, confidence, position_value))]
fn lvar_bangia(
    var: f64,
    spread_mean: f64,
    spread_vol: f64,
    confidence: f64,
    position_value: f64,
) -> PyResult<PyLvarBangiaScalar> {
    liquidity::lvar_bangia(var, spread_mean, spread_vol, confidence, position_value)
        .map(PyLvarBangiaScalar::from_inner)
        .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models.liquidity", "kyle_lambda")]
#[pyfunction]
fn kyle_lambda(
    py: Python<'_>,
    returns: Vec<f64>,
    volumes: Vec<f64>,
    reference_price: f64,
) -> Option<f64> {
    py.detach(move || liquidity::kyle_lambda(&returns, &volumes, reference_price))
}

/// Register the `models.liquidity` Python domain.
pub fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let m = crate::bindings::module_utils::new_submodule(parent, "liquidity")?;
    m.setattr(
        "__doc__",
        pydoc!("finstack_quant.models.liquidity", "__module__"),
    )?;
    m.add_class::<PyAlmgrenChrissModel>()?;
    m.add_class::<PyExecutionTrajectory>()?;
    m.add_class::<PyImpactEstimate>()?;
    m.add_class::<PyKyleLambdaModel>()?;
    m.add_class::<PyLiquidityProfile>()?;
    m.add_class::<PyLvarBangiaScalar>()?;
    m.add_class::<PyTradeParams>()?;
    m.add_function(wrap_pyfunction!(roll_effective_spread, &m)?)?;
    m.add_function(wrap_pyfunction!(amihud_illiquidity, &m)?)?;
    m.add_function(wrap_pyfunction!(days_to_liquidate, &m)?)?;
    m.add_function(wrap_pyfunction!(liquidity_tier, &m)?)?;
    m.add_function(wrap_pyfunction!(lvar_bangia, &m)?)?;
    m.add_function(wrap_pyfunction!(kyle_lambda, &m)?)?;
    let all = pyo3::types::PyList::new(
        py,
        [
            "AlmgrenChrissModel",
            "ExecutionTrajectory",
            "ImpactEstimate",
            "KyleLambdaModel",
            "LiquidityProfile",
            "LvarBangiaScalar",
            "TradeParams",
            "amihud_illiquidity",
            "days_to_liquidate",
            "kyle_lambda",
            "liquidity_tier",
            "lvar_bangia",
            "roll_effective_spread",
        ],
    )?;
    m.setattr("__all__", all)?;
    crate::bindings::module_utils::attach_submodule(parent, &m)?;
    Ok(())
}
