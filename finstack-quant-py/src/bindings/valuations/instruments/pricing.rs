//! Instrument pricing pipeline: canonical instrument envelope + market → ValuationResult.
//!
//! Also binds `PriceExtras`, stored `MetricPricingOverrides`, and
//! `MarketHistory` (historical scenarios for `hvar` / `expected_shortfall`).

use super::super::PyValuationResult;
use crate::bindings::core::config::PyFinstackConfig;
use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::core::money::PyMoney;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::extract::{extract_instrument, label, parse_label};
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::json_bridge::{opt_py_to_serde, py_to_serde};
use crate::bindings::valuations::convert::DetachError;
use crate::errors::{core_to_py, type_error};
use finstack_quant_valuations::instruments::cashflow_export::InstrumentCashflowEnvelope;
use finstack_quant_valuations::instruments::pricing_overrides::MetricPricingOverrides;
use finstack_quant_valuations::metrics::risk::{MarketHistory, MarketScenario};
use finstack_quant_valuations::pricer::{PriceExtras, RiskLadder};
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "MetricPricingOverrides")]
#[pyclass(
    name = "MetricPricingOverrides",
    module = "finstack_quant.valuations.instruments",
    frozen,
    eq
)]
#[derive(Clone, PartialEq)]
pub(crate) struct PyMetricPricingOverrides {
    pub(crate) inner: MetricPricingOverrides,
}

#[pymethods]
impl PyMetricPricingOverrides {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "MetricPricingOverrides.__init__")]
    #[new]
    #[pyo3(signature = (*, bump_config=None, theta_period=None, breakeven_config=None, theta_day_basis=None, var_config=None, carry_funding_amount=None, iv_controls=None))]
    #[pyo3(
        text_signature = "(*, bump_config=None, theta_period=None, breakeven_config=None, theta_day_basis=None, var_config=None, carry_funding_amount=None, iv_controls=None)"
    )]
    fn new(
        bump_config: Option<&Bound<'_, PyAny>>,
        theta_period: Option<&Bound<'_, PyAny>>,
        breakeven_config: Option<&Bound<'_, PyAny>>,
        theta_day_basis: Option<&str>,
        var_config: Option<&Bound<'_, PyAny>>,
        carry_funding_amount: Option<&PyMoney>,
        iv_controls: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        let theta_period = match theta_period {
            Some(value) if !value.is_none() => {
                Some(crate::bindings::core::dates::tenor::extract_tenor(value)?)
            }
            _ => None,
        };
        let bump_config = match bump_config {
            Some(value) => {
                opt_py_to_serde(value.py(), Some(value), "bump_config")?.unwrap_or_default()
            }
            None => Default::default(),
        };
        let breakeven_config = match breakeven_config {
            Some(value) => opt_py_to_serde(value.py(), Some(value), "breakeven_config")?,
            None => None,
        };
        let var_config = match var_config {
            Some(value) => opt_py_to_serde(value.py(), Some(value), "var_config")?,
            None => None,
        };
        let iv_controls = match iv_controls {
            Some(value) => opt_py_to_serde(value.py(), Some(value), "iv_controls")?,
            None => None,
        };
        let inner = MetricPricingOverrides {
            bump_config,
            theta_period,
            breakeven_config,
            theta_day_basis: theta_day_basis
                .map(|name| parse_label(name, "theta_day_basis"))
                .transpose()?,
            var_config,
            carry_funding_amount: carry_funding_amount.map(|money| money.inner),
            iv_controls,
        };
        inner.validate().map_err(core_to_py)?;
        Ok(Self { inner })
    }
}

crate::bindings::macros::serde_repr!(PyMetricPricingOverrides, "MetricPricingOverrides");

crate::bindings::macros::serde_getters!(
    PyMetricPricingOverrides(
        "MetricPricingOverrides",
        module = "finstack_quant.valuations.instruments._pricing"
    ) | s
        | {
            bump_config = &s.inner.bump_config;
            breakeven_config = &s.inner.breakeven_config;
            var_config = &s.inner.var_config;
            iv_controls = &s.inner.iv_controls;
        }
);

crate::bindings::macros::py_getters!(PyMetricPricingOverrides("MetricPricingOverrides", module = "finstack_quant.valuations.instruments._pricing") |s| {
    theta_period -> Option<crate::bindings::core::dates::tenor::PyTenor> =
        s.inner.theta_period.map(crate::bindings::core::dates::tenor::PyTenor::from_inner);
    theta_day_basis -> PyResult<Option<String>> = s.inner.theta_day_basis.as_ref().map(label).transpose();
    carry_funding_amount -> Option<PyMoney> = s.inner.carry_funding_amount.map(PyMoney::from_inner);
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "MarketHistory")]
#[pyclass(
    name = "MarketHistory",
    module = "finstack_quant.valuations.instruments",
    frozen
)]
#[derive(Clone)]
pub(crate) struct PyMarketHistory {
    pub(crate) inner: MarketHistory,
}

#[pymethods]
impl PyMarketHistory {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "MarketHistory.__init__")]
    #[new]
    #[pyo3(text_signature = "(base_date, scenarios)")]
    fn new(base_date: &Bound<'_, PyAny>, scenarios: &Bound<'_, PyAny>) -> PyResult<Self> {
        let base_date = crate::bindings::date_utils::py_to_date(base_date)?;
        let scenarios = scenarios
            .try_iter()?
            .map(|item| {
                crate::bindings::json_bridge::extract_typed_or_serde(
                    &item?,
                    "scenarios",
                    |scenario: &super::market_history::PyMarketScenario| scenario.inner.clone(),
                )
            })
            .collect::<PyResult<Vec<MarketScenario>>>()?;
        Ok(Self {
            inner: MarketHistory::new(base_date, scenarios),
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "MarketHistory.base_date")]
    #[getter]
    fn base_date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::date_utils::date_to_py(py, self.inner.base_date)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "MarketHistory.scenarios")]
    #[getter]
    fn scenarios<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.scenarios)
    }

    fn __len__(&self) -> usize {
        self.inner.len()
    }

    fn __repr__(&self) -> String {
        format!(
            "MarketHistory(base_date={}, scenarios=<{} items>)",
            self.inner.base_date,
            self.inner.scenarios.len()
        )
    }
}

crate::bindings::macros::wire_methods!(
    PyMetricPricingOverrides,
    MetricPricingOverrides,
    "MetricPricingOverrides",
    module = "finstack_quant.valuations.instruments._pricing",
    validate
);

crate::bindings::macros::wire_methods!(
    PyMarketHistory,
    MarketHistory,
    "MarketHistory",
    module = "finstack_quant.valuations.instruments._pricing"
);

impl PyMarketHistory {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = finstack_quant_valuations::metrics::risk::market_history_to_table(&self.inner)
            .map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

crate::bindings::macros::tabular_methods!(
    PyMarketHistory,
    "MarketHistory",
    module = "finstack_quant.valuations.instruments._pricing"
);

/// Coerce ``MetricPricingOverrides | dict`` into the Rust struct an
/// instrument builder stores.
///
/// # Arguments
///
/// * `obj` - A typed ``MetricPricingOverrides`` or a dict of override
///   fields; unknown fields are rejected.
pub(crate) fn metric_pricing_overrides_from_py(
    obj: &Bound<'_, PyAny>,
) -> PyResult<MetricPricingOverrides> {
    crate::bindings::json_bridge::extract_typed_or_serde(
        obj,
        "metric_pricing_overrides",
        |overrides: &PyMetricPricingOverrides| overrides.inner.clone(),
    )
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "PriceExtras")]
#[pyclass(
    name = "PriceExtras",
    module = "finstack_quant.valuations.instruments",
    frozen
)]
struct PyPriceExtras {
    inner: PriceExtras,
}

crate::bindings::macros::serde_repr!(PyPriceExtras, "PriceExtras");

crate::bindings::macros::wire_methods!(
    PyPriceExtras,
    PriceExtras,
    "PriceExtras",
    module = "finstack_quant.valuations.instruments._pricing"
);

#[pymethods]
impl PyPriceExtras {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "PriceExtras.__init__")]
    #[new]
    #[pyo3(signature = (*, metric_pricing_overrides=None, instrument_pricing_overrides=None, market_history=None, explain=false, config=None, capture=None))]
    fn new(
        py: Python<'_>,
        metric_pricing_overrides: Option<&Bound<'_, PyDict>>,
        instrument_pricing_overrides: Option<&Bound<'_, PyDict>>,
        market_history: Option<&PyMarketHistory>,
        explain: bool,
        config: Option<PyRef<'_, PyFinstackConfig>>,
        capture: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        let metric_pricing_overrides = metric_pricing_overrides
            .map(|value| py_to_serde(py, value.as_any(), "metric_pricing_overrides"))
            .transpose()?;
        let instrument_pricing_overrides = instrument_pricing_overrides
            .map(|value| py_to_serde(py, value.as_any(), "instrument_pricing_overrides"))
            .transpose()?;
        Ok(Self {
            inner: PriceExtras {
                capture: opt_py_to_serde(py, capture, "CaptureRequest")?,
                metric_pricing_overrides,
                instrument_pricing_overrides,
                market_history: market_history.map(|history| history.inner.clone()),
                explain,
                config: config.map(|config| config.inner.clone()),
            },
        })
    }
}

crate::bindings::macros::py_getters!(PyPriceExtras("PriceExtras", module = "finstack_quant.valuations.instruments._pricing") |s| {
    explain -> bool = s.inner.explain;
    config -> Option<PyFinstackConfig> = s
        .inner
        .config
        .clone()
        .map(|inner| PyFinstackConfig { inner });
});

crate::bindings::macros::serde_getters!(
    PyPriceExtras(
        "PriceExtras",
        module = "finstack_quant.valuations.instruments._pricing"
    ) | s
        | {
            capture = &s.inner.capture;
        }
);

/// Read the optional ``extras`` argument of the pricing entry points.
///
/// Accepts ``None`` (no extras), a typed ``PriceExtras``, or a dict of extras.
/// The metric patch must be a dict. Typed ``MarketHistory`` wrappers inside a
/// dict serialize through the shared ``json.dumps`` hook.
///
/// # Arguments
///
/// * `py` - GIL token used for ``json.dumps`` on dict inputs.
/// * `extras` - The caller's ``extras`` argument; unknown keys are rejected
///   with ``ValueError``.
fn price_extras_from_py(
    py: Python<'_>,
    extras: Option<&Bound<'_, PyAny>>,
) -> PyResult<PriceExtras> {
    let Some(value) = extras else {
        return Ok(PriceExtras::default());
    };
    if let Ok(typed) = value.cast::<PyPriceExtras>() {
        return Ok(typed.borrow().inner.clone());
    }
    let dict = value
        .cast::<PyDict>()
        .map_err(|_| type_error("extras must be a PriceExtras or dict"))?;
    if let Some(patch) = dict.get_item("metric_pricing_overrides")?
        && !patch.is_none()
        && !patch.is_instance_of::<PyDict>()
    {
        return Err(type_error("metric_pricing_overrides must be a dict"));
    }
    py_to_serde(py, dict.as_any(), "PriceExtras")
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "price_instrument")]
#[pyfunction]
#[pyo3(signature = (instrument, market, as_of, model="default", metrics=None, extras=None))]
#[pyo3(text_signature = "(instrument, market, as_of, model='default', metrics=None, extras=None)")]
fn price_instrument(
    py: Python<'_>,
    instrument: &Bound<'_, PyAny>,
    market: PyRef<'_, PyMarketContext>,
    as_of: &Bound<'_, PyAny>,
    model: &str,
    metrics: Option<Vec<String>>,
    extras: Option<&Bound<'_, PyAny>>,
) -> PyResult<PyValuationResult> {
    let extras = price_extras_from_py(py, extras)?;
    let instrument = extract_instrument(instrument)?;
    let market = &market.inner;
    let as_of = crate::bindings::date_utils::extract_date_iso(as_of);
    let metrics = metrics.unwrap_or_default();
    let inner = py
        .detach(|| {
            let instrument = instrument
                .into_parsed(
                    extras.metric_pricing_overrides.as_ref(),
                    extras.instrument_pricing_overrides.as_ref(),
                )
                .map_err(DetachError::Core)?;
            let as_of = as_of.map_err(DetachError::Py)?;
            finstack_quant_valuations::pricer::price_instrument(
                &instrument,
                market,
                &as_of,
                model,
                &metrics,
                extras.into_pricing_options(
                    finstack_quant_calibration::recalibration::pricing_options(),
                ),
            )
            .map_err(DetachError::Core)
        })
        .map_err(DetachError::into_py)?;
    Ok(PyValuationResult { inner })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "RiskLadder")]
#[pyclass(
    name = "RiskLadder",
    module = "finstack_quant.valuations.instruments",
    frozen
)]
pub(crate) struct PyRiskLadder {
    pub(crate) inner: RiskLadder,
}

crate::bindings::macros::serde_repr!(PyRiskLadder, "RiskLadder");
crate::bindings::macros::wire_methods!(
    PyRiskLadder,
    RiskLadder,
    "RiskLadder",
    module = "finstack_quant.valuations.instruments._pricing",
    validate
);

crate::bindings::macros::py_getters!(PyRiskLadder("RiskLadder", module = "finstack_quant.valuations.instruments._pricing") |s| {
    instrument_id -> String = s.inner.instrument_id.clone();
    currency -> String = s.inner.currency.to_string();
    shock_unit -> String = s.inner.shock_unit.clone();
    step -> f64 = s.inner.step;
    shock -> Vec<f64> = s.inner.shock.clone();
    spot -> Vec<Option<f64>> = s.inner.spot.clone();
    pv -> Vec<f64> = s.inner.pv.clone();
    pnl -> Vec<f64> = s.inner.pnl.clone();
    delta -> Vec<f64> = s.inner.delta.clone();
    gamma -> Vec<f64> = s.inner.gamma.clone();
});

crate::bindings::macros::py_py_getters!(PyRiskLadder("RiskLadder", module = "finstack_quant.valuations.instruments._pricing") |s, py, 'py| {
    as_of -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.as_of);
});

crate::bindings::macros::plot_accessor!(
    PyRiskLadder,
    "RiskLadder",
    module = "finstack_quant.valuations.instruments._pricing"
);

crate::bindings::macros::tabular_methods!(
    PyRiskLadder,
    "RiskLadder",
    module = "finstack_quant.valuations.instruments._pricing",
    table = to_table
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "risk_ladder")]
#[pyfunction]
#[pyo3(signature = (reprice, *, spot=None, shocks=None, step=None))]
fn risk_ladder(
    reprice: &Bound<'_, PyAny>,
    spot: Option<f64>,
    shocks: Option<Vec<f64>>,
    step: Option<f64>,
) -> PyResult<PyRiskLadder> {
    let inner = finstack_quant_valuations::pricer::risk_ladder(
        |shock| {
            let result = reprice.call1((shock,)).map_err(DetachError::Py)?;
            let valuation = result.cast::<PyValuationResult>().map_err(|_| {
                DetachError::Py(type_error("reprice must return a ValuationResult"))
            })?;
            Ok(valuation.borrow().inner.clone())
        },
        spot,
        shocks.as_deref(),
        step,
    )
    .map_err(DetachError::into_py)?;
    Ok(PyRiskLadder { inner })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "standard_option_greeks")]
#[pyfunction]
#[pyo3(signature = (instrument, market, as_of, model="default", extras=None))]
#[pyo3(text_signature = "(instrument, market, as_of, model='default', extras=None)")]
fn standard_option_greeks<'py>(
    py: Python<'py>,
    instrument: &Bound<'py, PyAny>,
    market: PyRef<'py, PyMarketContext>,
    as_of: &Bound<'py, PyAny>,
    model: &str,
    extras: Option<&Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyDict>> {
    let extras = price_extras_from_py(py, extras)?;
    let instrument = extract_instrument(instrument)?;
    let market = &market.inner;
    let as_of = crate::bindings::date_utils::extract_date_iso(as_of);
    let pairs = py
        .detach(|| {
            let instrument = instrument
                .into_parsed(
                    extras.metric_pricing_overrides.as_ref(),
                    extras.instrument_pricing_overrides.as_ref(),
                )
                .map_err(DetachError::Core)?;
            let as_of = as_of.map_err(DetachError::Py)?;
            finstack_quant_valuations::pricer::standard_option_greeks(
                &instrument,
                market,
                &as_of,
                model,
                extras.into_pricing_options(
                    finstack_quant_calibration::recalibration::pricing_options(),
                ),
            )
            .map_err(DetachError::Core)
        })
        .map_err(DetachError::into_py)?;
    let out = PyDict::new(py);
    for (metric, value) in pairs {
        out.set_item(metric, value)?;
    }
    Ok(out)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "list_standard_metrics")]
#[pyfunction]
fn list_standard_metrics() -> Vec<String> {
    finstack_quant_valuations::pricer::list_standard_metrics()
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "list_standard_metrics_grouped")]
#[pyfunction]
fn list_standard_metrics_grouped() -> std::collections::BTreeMap<String, Vec<String>> {
    finstack_quant_valuations::pricer::list_standard_metrics_grouped()
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "metrics_for_instrument")]
#[pyfunction]
#[pyo3(text_signature = "(instrument_type)")]
fn metrics_for_instrument(
    instrument_type: &str,
) -> PyResult<std::collections::BTreeMap<String, Vec<String>>> {
    finstack_quant_valuations::pricer::metrics_for_instrument(instrument_type).map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "price_driver_fields")]
#[pyfunction]
fn price_driver_fields() -> Vec<&'static str> {
    finstack_quant_valuations::instruments::pricing_overrides::price_driver_fields()
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "standard_deal_families")]
#[pyfunction]
#[pyo3(text_signature = "()")]
fn standard_deal_families(py: Python<'_>) -> PyResult<Bound<'_, PyAny>> {
    let families = finstack_quant_valuations::instruments::fixed_income::structured_credit::standard_deal_families()
        .map_err(core_to_py)?;
    serde_to_py(py, &families)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "list_models")]
#[pyfunction]
fn list_models() -> Vec<String> {
    finstack_quant_valuations::pricer::list_models()
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "list_models_grouped")]
#[pyfunction]
fn list_models_grouped() -> std::collections::BTreeMap<String, Vec<String>> {
    finstack_quant_valuations::pricer::list_models_grouped()
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "instrument_cashflows")]
#[pyfunction]
#[pyo3(text_signature = "(instrument, market, as_of, model)")]
fn instrument_cashflows(
    py: Python<'_>,
    instrument: &Bound<'_, PyAny>,
    market: PyRef<'_, PyMarketContext>,
    as_of: &Bound<'_, PyAny>,
    model: &str,
) -> PyResult<PyInstrumentCashflowEnvelope> {
    let instrument = extract_instrument(instrument)?;
    let market = &market.inner;
    let as_of = crate::bindings::date_utils::extract_date_iso(as_of);
    py.detach(|| {
        let instrument = instrument
            .into_parsed(None, None)
            .map_err(DetachError::Core)?;
        let as_of = as_of.map_err(DetachError::Py)?;
        finstack_quant_valuations::instruments::cashflow_export::instrument_cashflows_validated(
            instrument.lifecycle(),
            market,
            &as_of,
            model,
        )
        .map_err(DetachError::Core)
    })
    .map(|inner| PyInstrumentCashflowEnvelope { inner })
    .map_err(DetachError::into_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "InstrumentCashflowEnvelope")]
#[pyclass(
    name = "InstrumentCashflowEnvelope",
    module = "finstack_quant.valuations.instruments",
    frozen
)]
#[derive(Clone)]
pub(crate) struct PyInstrumentCashflowEnvelope {
    pub(crate) inner: InstrumentCashflowEnvelope,
}

#[pymethods]
impl PyInstrumentCashflowEnvelope {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "InstrumentCashflowEnvelope.native_pv_by_period")]
    fn native_pv_by_period(
        &self,
        periods: PyRef<'_, crate::bindings::core::dates::periods::PyPeriodPlan>,
    ) -> PyResult<crate::bindings::cashflows::aggregation::PyPeriodAggregation> {
        self.inner
            .native_pv_by_period(&periods.inner)
            .map(crate::bindings::cashflows::aggregation::PyPeriodAggregation::from_inner)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "InstrumentCashflowEnvelope.cash_amount")]
    #[pyo3(text_signature = "($self, kinds, start, end)")]
    fn cash_amount(
        &self,
        kinds: Vec<Bound<'_, PyAny>>,
        start: &Bound<'_, PyAny>,
        end: &Bound<'_, PyAny>,
    ) -> PyResult<crate::bindings::core::money::PyMoney> {
        let kinds = kinds
            .iter()
            .map(crate::bindings::core::cashflow::extract_cf_kind)
            .collect::<PyResult<Vec<_>>>()?;
        self.inner
            .cash_amount(
                &kinds,
                crate::bindings::date_utils::py_to_date(start)?,
                crate::bindings::date_utils::py_to_date(end)?,
            )
            .map(crate::bindings::core::money::PyMoney::from_inner)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "InstrumentCashflowEnvelope.totals_by_kind")]
    #[pyo3(text_signature = "($self)")]
    fn totals_by_kind(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.totals_by_kind().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "InstrumentCashflowEnvelope.calendar_year_ladder_by_currency")]
    #[pyo3(text_signature = "($self)")]
    fn calendar_year_ladder_by_currency<'py>(
        &self,
        py: Python<'py>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let ladders = self
            .inner
            .calendar_year_ladder_by_currency()
            .map_err(crate::errors::core_to_py)?;
        serde_to_py(py, &ladders)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "InstrumentCashflowEnvelope.to_pandas")]
    #[pyo3(text_signature = "($self)")]
    fn to_pandas<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        self.to_arrow_table()?.to_pandas_with_datetime_dates(py)
    }

    fn __repr__(&self) -> String {
        format!(
            "InstrumentCashflowEnvelope(instrument_id={:?}, model={:?}, flows=<{} rows>, total_pv={})",
            self.inner.instrument_id,
            self.inner.model,
            self.inner.flows.len(),
            self.inner.total_pv
        )
    }
}

crate::bindings::macros::py_py_getters!(PyInstrumentCashflowEnvelope("InstrumentCashflowEnvelope", module = "finstack_quant.valuations.instruments._pricing") |s, py, 'py| {
    as_of -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.as_of);
});

crate::bindings::macros::serde_getters!(
    PyInstrumentCashflowEnvelope(
        "InstrumentCashflowEnvelope",
        module = "finstack_quant.valuations.instruments._pricing"
    ) | s
        | {
            opening = &s.inner.opening;
            flows = &s.inner.flows;
            recovery = &s.inner.recovery;
        }
);

crate::bindings::macros::plot_accessor!(
    PyInstrumentCashflowEnvelope,
    "InstrumentCashflowEnvelope",
    module = "finstack_quant.valuations.instruments._pricing"
);

crate::bindings::macros::wire_methods!(
    PyInstrumentCashflowEnvelope,
    InstrumentCashflowEnvelope,
    "InstrumentCashflowEnvelope",
    module = "finstack_quant.valuations.instruments._pricing"
);

crate::bindings::macros::py_getters!(PyInstrumentCashflowEnvelope("InstrumentCashflowEnvelope", module = "finstack_quant.valuations.instruments._pricing") |s| {
    instrument_id -> String = s.inner.instrument_id.clone();

    currency -> String = s.inner.currency.to_string();

    model -> String = s.inner.model.clone();

    discount_curve_id -> Option<String> = s.inner.discount_curve_id.as_ref().map(ToString::to_string);

    credit_curve_id -> Option<String> = s.inner.credit_curve_id.as_ref().map(ToString::to_string);

    recovery_rate -> Option<f64> = s.inner.recovery_rate;

    scenario_price_shock_decimal -> Option<f64> = s.inner.scenario_price_shock_decimal;

    total_pv -> f64 = s.inner.total_pv;

    reconciles_with_base_value -> bool = s.inner.reconciles_with_base_value;
});

impl PyInstrumentCashflowEnvelope {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

crate::bindings::macros::tabular_methods!(
    PyInstrumentCashflowEnvelope,
    "InstrumentCashflowEnvelope",
    module = "finstack_quant.valuations.instruments._pricing",
    custom_pandas
);

/// Register pricing functions on the valuations submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyMetricPricingOverrides>()?;
    m.add_class::<PyMarketHistory>()?;
    m.add_class::<PyPriceExtras>()?;
    m.add_class::<PyRiskLadder>()?;
    m.add_class::<PyInstrumentCashflowEnvelope>()?;
    m.add_function(pyo3::wrap_pyfunction!(instrument_cashflows, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(price_instrument, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(risk_ladder, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(standard_option_greeks, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(list_models, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(list_models_grouped, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(list_standard_metrics, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(list_standard_metrics_grouped, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(price_driver_fields, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(standard_deal_families, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(metrics_for_instrument, m)?)?;
    Ok(())
}

/// Names this module contributes to `finstack_quant.valuations.instruments.__all__`.
///
/// Extend this list (sorted) when adding a class or function here; `mod.rs`
/// merges every submodule list so registration stays in one place per file.
pub(crate) const EXPORTS: &[&str] = &[
    "InstrumentCashflowEnvelope",
    "MarketHistory",
    "MetricPricingOverrides",
    "PriceExtras",
    "RiskLadder",
    "instrument_cashflows",
    "list_models",
    "list_models_grouped",
    "list_standard_metrics",
    "list_standard_metrics_grouped",
    "metrics_for_instrument",
    "price_driver_fields",
    "price_instrument",
    "risk_ladder",
    "standard_deal_families",
    "standard_option_greeks",
];
