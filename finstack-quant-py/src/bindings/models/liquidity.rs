//! Python bindings for the `finstack-quant-models::liquidity` submodule.
//!
//! Exposes market microstructure liquidity modeling: spread estimation
//! (Roll, Amihud), liquidity-adjusted VaR (Bangia et al.), market impact
//! (Almgren-Chriss, Kyle) and tier classification.
//!
//! Series inputs accept real numeric arrays and sequences. Results are
//! typed wrappers over the canonical Rust structs
//! (`LvarBangiaScalar`, `ImpactEstimate`, `ExecutionTrajectory`) with JSON,
//! Arrow and pandas exports. Only source inputs support restoration.

use crate::bindings::core::table::{PyArrowTable, PyLabeledSeries};
use crate::bindings::dataframe_utils::{extract_f64_vec, integer, real};
use crate::bindings::macros::{
    py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_models::liquidity::{
    self, AlmgrenChrissModel, ExecutionTrajectory, ImpactEstimate, KyleLambdaModel,
    LiquidationHorizon, LiquidityProfile, LvarBangiaScalar, TradeParams, TradingLiquidity,
};
use pyo3::prelude::*;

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

#[pymethods]
impl PyLiquidityProfile {
    #[new]
    #[pyo3(
        signature = (**fields),
        text_signature = "(*, instrument_id, bid, ask, avg_daily_volume, observation_days, spread_volatility)"
    )]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, pyo3::types::PyDict>>) -> PyResult<Self> {
        let inner: LiquidityProfile =
            crate::bindings::json_bridge::fields_from_py(py, fields, "LiquidityProfile")?;
        Ok(Self { inner })
    }
}

serde_repr!(PyLiquidityProfile, "LiquidityProfile");

py_getters!(PyLiquidityProfile("LiquidityProfile", module = "finstack_quant.models.liquidity") |s| {
    instrument_id -> String = s.inner.instrument_id().to_owned();
    mid -> f64 = s.inner.mid();
    bid -> f64 = s.inner.bid();
    ask -> f64 = s.inner.ask();
    avg_daily_volume -> f64 = s.inner.avg_daily_volume();
    observation_days -> u32 = s.inner.observation_days();
    spread -> f64 = s.inner.spread();
    relative_spread -> PyResult<f64> = s.inner.relative_spread().map_err(core_to_py);
    half_spread -> PyResult<f64> = s.inner.half_spread().map_err(core_to_py);
    relative_spread_volatility -> PyResult<Option<f64>> = s.inner.relative_spread_volatility().map_err(core_to_py);
});

serde_getters!(
    PyLiquidityProfile(
        "LiquidityProfile",
        module = "finstack_quant.models.liquidity"
    ) | s
        | {
            spread_volatility = &s.inner.spread_volatility();
        }
);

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
    #[pyo3(text_signature = "(quantity, horizon_days, daily_volatility, reference_price)")]
    fn new(
        #[pyo3(from_py_with = real)] quantity: f64,
        #[pyo3(from_py_with = real)] horizon_days: f64,
        #[pyo3(from_py_with = real)] daily_volatility: f64,
        #[pyo3(from_py_with = real)] reference_price: f64,
    ) -> PyResult<Self> {
        TradeParams::new(quantity, horizon_days, daily_volatility, reference_price)
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

serde_repr!(PyTradeParams, "TradeParams");

py_getters!(PyTradeParams("TradeParams", module = "finstack_quant.models.liquidity") |s| {
    quantity -> f64 = s.inner.quantity();
    horizon_days -> f64 = s.inner.horizon_days();
    daily_volatility -> f64 = s.inner.daily_volatility();
    reference_price -> f64 = s.inner.reference_price();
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
    eq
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
    permanent_impact -> f64 = s.inner.permanent_impact();
    temporary_impact -> f64 = s.inner.temporary_impact();
    total_cost -> f64 = s.inner.total_cost();
    cost_bp -> Option<f64> = s.inner.cost_bp();
    execution_risk -> f64 = s.inner.execution_risk();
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
#[pymethods]
impl PyImpactEstimate {
    #[doc = pydoc!("finstack_quant.models.liquidity","ImpactEstimate.to_json")]
    fn to_json(&self) -> PyResult<String> {
        crate::bindings::json_bridge::serialize_json_with_context(
            &self.inner,
            "failed to serialize ImpactEstimate",
        )
    }
}

#[doc = pydoc!("finstack_quant.models.liquidity", "ExecutionTrajectory")]
#[pyclass(
    name = "ExecutionTrajectory",
    module = "finstack_quant.models.liquidity",
    frozen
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
    quantities -> Vec<f64> = s.inner.quantities().to_vec();
    remaining -> Vec<f64> = s.inner.remaining().to_vec();
    time_points -> Vec<f64> = s.inner.time_points().to_vec();
    expected_cost -> f64 = s.inner.expected_cost();
    cost_variance -> f64 = s.inner.cost_variance();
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
#[pymethods]
impl PyExecutionTrajectory {
    #[doc = pydoc!("finstack_quant.models.liquidity","ExecutionTrajectory.to_json")]
    fn to_json(&self) -> PyResult<String> {
        crate::bindings::json_bridge::serialize_json_with_context(
            &self.inner,
            "failed to serialize ExecutionTrajectory",
        )
    }
}

#[doc = pydoc!("finstack_quant.models.liquidity", "LvarBangiaScalar")]
#[pyclass(
    name = "LvarBangiaScalar",
    module = "finstack_quant.models.liquidity",
    frozen,
    eq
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
    var -> f64 = s.inner.var();
    spread_cost -> f64 = s.inner.spread_cost();
    lvar -> f64 = s.inner.lvar();
    lvar_ratio -> Option<f64> = s.inner.lvar_ratio();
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
#[pymethods]
impl PyLvarBangiaScalar {
    #[doc = pydoc!("finstack_quant.models.liquidity","LvarBangiaScalar.to_json")]
    fn to_json(&self) -> PyResult<String> {
        crate::bindings::json_bridge::serialize_json_with_context(
            &self.inner,
            "failed to serialize LvarBangiaScalar",
        )
    }
}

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
    fn new(
        #[pyo3(from_py_with = real)] gamma: f64,
        #[pyo3(from_py_with = real)] eta: f64,
        #[pyo3(from_py_with = real)] delta: f64,
    ) -> PyResult<Self> {
        AlmgrenChrissModel::new(gamma, eta, delta)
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
    #[pyo3(text_signature = "($self, params, num_buckets, risk_aversion)")]
    fn optimal_trajectory(
        &self,
        py: Python<'_>,
        params: PyTradeParams,
        #[pyo3(from_py_with = integer)] num_buckets: usize,
        #[pyo3(from_py_with = real)] risk_aversion: f64,
    ) -> PyResult<PyExecutionTrajectory> {
        py.detach(|| {
            self.inner
                .optimal_trajectory(&params.inner, num_buckets, risk_aversion)
        })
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
    fn new(#[pyo3(from_py_with = real)] lambda_: f64) -> PyResult<Self> {
        KyleLambdaModel::new(lambda_)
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

    #[doc = pydoc!("finstack_quant.models.liquidity", "KyleLambdaModel.uniform_trajectory")]
    #[pyo3(text_signature = "($self, params, num_buckets)")]
    fn uniform_trajectory(
        &self,
        py: Python<'_>,
        params: PyTradeParams,
        #[pyo3(from_py_with = integer)] num_buckets: usize,
    ) -> PyResult<PyExecutionTrajectory> {
        py.detach(|| self.inner.uniform_trajectory(&params.inner, num_buckets))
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
fn roll_effective_spread(py: Python<'_>, returns: &Bound<'_, PyAny>) -> PyResult<Option<f64>> {
    let returns = extract_f64_vec(returns, "returns")?;
    py.detach(move || liquidity::roll_effective_spread(&returns))
        .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models.liquidity", "amihud_illiquidity")]
#[pyfunction]
fn amihud_illiquidity(
    py: Python<'_>,
    returns: &Bound<'_, PyAny>,
    cash_turnover: &Bound<'_, PyAny>,
) -> PyResult<Option<f64>> {
    let returns = extract_f64_vec(returns, "returns")?;
    let cash_turnover = extract_f64_vec(cash_turnover, "cash_turnover")?;
    py.detach(move || liquidity::amihud_illiquidity(&returns, &cash_turnover))
        .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models.liquidity", "LiquidationHorizon")]
#[pyclass(
    name = "LiquidationHorizon",
    module = "finstack_quant.models.liquidity",
    frozen,
    eq
)]
#[derive(Clone, Debug, PartialEq)]
pub struct PyLiquidationHorizon {
    pub(crate) inner: LiquidationHorizon,
}

serde_repr!(PyLiquidationHorizon, "LiquidationHorizon");

py_getters!(PyLiquidationHorizon("LiquidationHorizon", module = "finstack_quant.models.liquidity") |s| {
    kind -> &'static str = match s.inner {
        LiquidationHorizon::Finite { .. } => "finite",
        LiquidationHorizon::NoCapacity => "no_capacity",
    };
    days -> Option<f64> = s.inner.days();
});

#[pymethods]
impl PyLiquidationHorizon {
    #[doc = pydoc!("finstack_quant.models.liquidity","LiquidationHorizon.to_json")]
    fn to_json(&self) -> PyResult<String> {
        crate::bindings::json_bridge::serialize_json_with_context(
            &self.inner,
            "failed to serialize LiquidationHorizon",
        )
    }
}

#[doc = pydoc!("finstack_quant.models.liquidity", "days_to_liquidate")]
#[pyfunction]
fn days_to_liquidate(
    #[pyo3(from_py_with = real)] position_quantity: f64,
    #[pyo3(from_py_with = real)] adv: f64,
    #[pyo3(from_py_with = real)] participation_rate: f64,
) -> PyResult<PyLiquidationHorizon> {
    liquidity::days_to_liquidate(position_quantity, adv, participation_rate)
        .map(|inner| PyLiquidationHorizon { inner })
        .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models.liquidity", "TradingLiquidity")]
#[pyclass(
    name = "TradingLiquidity",
    module = "finstack_quant.models.liquidity",
    frozen,
    eq
)]
#[derive(Clone, Debug, PartialEq)]
pub struct PyTradingLiquidity {
    pub(crate) inner: TradingLiquidity,
}

serde_repr!(PyTradingLiquidity, "TradingLiquidity");

py_getters!(PyTradingLiquidity("TradingLiquidity", module = "finstack_quant.models.liquidity") |s| {
    observation_days -> u32 = s.inner.observation_days;
    last_close -> f64 = s.inner.last_close;
    avg_daily_volume -> f64 = s.inner.avg_daily_volume;
    roll_spread -> Option<f64> = s.inner.roll_spread;
    amihud -> Option<f64> = s.inner.amihud;
    kyle_proxy -> Option<f64> = s.inner.kyle_proxy;
});

#[pymethods]
impl PyTradingLiquidity {
    #[doc = pydoc!("finstack_quant.models.liquidity", "TradingLiquidity.units_for_value")]
    #[pyo3(text_signature = "($self, value)")]
    fn units_for_value(&self, #[pyo3(from_py_with = real)] value: f64) -> PyResult<f64> {
        self.inner.units_for_value(value).map_err(core_to_py)
    }
}

impl PyTradingLiquidity {
    fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

wire_methods!(
    PyTradingLiquidity,
    TradingLiquidity,
    "TradingLiquidity",
    module = "finstack_quant.models.liquidity"
);

tabular_methods!(
    PyTradingLiquidity,
    "TradingLiquidity",
    module = "finstack_quant.models.liquidity"
);

#[doc = pydoc!("finstack_quant.models.liquidity", "trading_liquidity")]
#[pyfunction]
fn trading_liquidity(
    py: Python<'_>,
    closes: &Bound<'_, PyAny>,
    volumes: &Bound<'_, PyAny>,
) -> PyResult<PyTradingLiquidity> {
    let closes = extract_f64_vec(closes, "closes")?;
    let volumes = extract_f64_vec(volumes, "volumes")?;
    py.detach(move || liquidity::trading_liquidity(&closes, &volumes))
        .map(|inner| PyTradingLiquidity { inner })
        .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models.liquidity", "liquidity_tier")]
#[pyfunction]
fn liquidity_tier(
    #[pyo3(from_py_with = real)] days_to_liquidate: f64,
    thresholds: &Bound<'_, PyAny>,
) -> PyResult<String> {
    let thresholds = extract_f64_vec(thresholds, "thresholds")?
        .try_into()
        .map_err(|_| crate::errors::type_error("thresholds must contain four cutoffs"))?;
    let tier = liquidity::liquidity_tier(days_to_liquidate, thresholds).map_err(core_to_py)?;
    crate::bindings::extract::label(&tier)
}

#[doc = pydoc!("finstack_quant.models.liquidity", "lvar_bangia")]
#[pyfunction]
fn lvar_bangia(
    #[pyo3(from_py_with = real)] var: f64,
    #[pyo3(from_py_with = real)] position_value: f64,
    #[pyo3(from_py_with = real)] stressed_spread: f64,
) -> PyResult<PyLvarBangiaScalar> {
    liquidity::lvar_bangia(var, position_value, stressed_spread)
        .map(PyLvarBangiaScalar::from_inner)
        .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models.liquidity", "lvar_bangia_from_return_var")]
#[pyfunction]
fn lvar_bangia_from_return_var(
    #[pyo3(from_py_with = real)] var_return: f64,
    #[pyo3(from_py_with = real)] position_value: f64,
    #[pyo3(from_py_with = real)] stressed_spread: f64,
) -> PyResult<PyLvarBangiaScalar> {
    liquidity::lvar_bangia_from_return_var(var_return, position_value, stressed_spread)
        .map(PyLvarBangiaScalar::from_inner)
        .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models.liquidity", "liquidation_table")]
#[pyfunction]
fn liquidation_table(
    position_ids: Vec<String>,
    quantities: &Bound<'_, PyAny>,
    daily_volumes: &Bound<'_, PyAny>,
    #[pyo3(from_py_with = real)] participation_rate: f64,
    tier_thresholds: &Bound<'_, PyAny>,
) -> PyResult<PyArrowTable> {
    let quantities = extract_f64_vec(quantities, "quantities")?;
    let daily_volumes = extract_f64_vec(daily_volumes, "daily_volumes")?;
    let tier_thresholds = extract_f64_vec(tier_thresholds, "tier_thresholds")?
        .try_into()
        .map_err(|_| crate::errors::type_error("tier_thresholds must contain four cutoffs"))?;
    let table = liquidity::liquidation_table(
        &position_ids,
        &quantities,
        &daily_volumes,
        participation_rate,
        tier_thresholds,
    )
    .map_err(core_to_py)?;
    PyArrowTable::from_envelope(&table)
}

#[doc = pydoc!("finstack_quant.models.liquidity", "lvar_bangia_table")]
#[pyfunction]
fn lvar_bangia_table(
    position_ids: Vec<String>,
    var_returns: &Bound<'_, PyAny>,
    position_values: &Bound<'_, PyAny>,
    stressed_spreads: &Bound<'_, PyAny>,
) -> PyResult<PyArrowTable> {
    let var_returns = extract_f64_vec(var_returns, "var_returns")?;
    let position_values = extract_f64_vec(position_values, "position_values")?;
    let stressed_spreads = extract_f64_vec(stressed_spreads, "stressed_spreads")?;
    let table = liquidity::lvar_bangia_table(
        &position_ids,
        &var_returns,
        &position_values,
        &stressed_spreads,
    )
    .map_err(core_to_py)?;
    PyArrowTable::from_envelope(&table)
}

#[doc = pydoc!("finstack_quant.models.liquidity", "kyle_volume_proxy")]
#[pyfunction]
fn kyle_volume_proxy(
    py: Python<'_>,
    returns: &Bound<'_, PyAny>,
    share_volumes: &Bound<'_, PyAny>,
    #[pyo3(from_py_with = real)] reference_price: f64,
) -> PyResult<Option<f64>> {
    let returns = extract_f64_vec(returns, "returns")?;
    let share_volumes = extract_f64_vec(share_volumes, "share_volumes")?;
    py.detach(move || liquidity::kyle_volume_proxy(&returns, &share_volumes, reference_price))
        .map_err(core_to_py)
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
    m.add_class::<PyLiquidationHorizon>()?;
    m.add_class::<PyLiquidityProfile>()?;
    m.add_class::<PyLvarBangiaScalar>()?;
    m.add_class::<PyTradeParams>()?;
    m.add_class::<PyTradingLiquidity>()?;
    m.add_function(wrap_pyfunction!(roll_effective_spread, &m)?)?;
    m.add_function(wrap_pyfunction!(amihud_illiquidity, &m)?)?;
    m.add_function(wrap_pyfunction!(days_to_liquidate, &m)?)?;
    m.add_function(wrap_pyfunction!(liquidity_tier, &m)?)?;
    m.add_function(wrap_pyfunction!(lvar_bangia, &m)?)?;
    m.add_function(wrap_pyfunction!(lvar_bangia_from_return_var, &m)?)?;
    m.add_function(wrap_pyfunction!(lvar_bangia_table, &m)?)?;
    m.add_function(wrap_pyfunction!(liquidation_table, &m)?)?;
    m.add_function(wrap_pyfunction!(kyle_volume_proxy, &m)?)?;
    m.add_function(wrap_pyfunction!(trading_liquidity, &m)?)?;
    let all = pyo3::types::PyList::new(
        py,
        [
            "AlmgrenChrissModel",
            "ExecutionTrajectory",
            "ImpactEstimate",
            "KyleLambdaModel",
            "LiquidationHorizon",
            "LiquidityProfile",
            "LvarBangiaScalar",
            "TradeParams",
            "TradingLiquidity",
            "amihud_illiquidity",
            "days_to_liquidate",
            "kyle_volume_proxy",
            "liquidation_table",
            "liquidity_tier",
            "lvar_bangia",
            "lvar_bangia_from_return_var",
            "lvar_bangia_table",
            "roll_effective_spread",
            "trading_liquidity",
        ],
    )?;
    m.setattr("__all__", all)?;
    crate::bindings::module_utils::attach_submodule(parent, &m)?;
    Ok(())
}
