//! Instrument pricing pipeline: canonical instrument envelope + market → ValuationResult.
//!
//! Also binds `PriceExtras`, stored `MetricPricingOverrides`, and
//! `MarketHistory` (historical scenarios for `hvar` / `expected_shortfall`).

use super::super::PyValuationResult;
use crate::bindings::core::config::PyFinstackConfig;
use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::extract::{extract_instrument, label, parse_label};
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::module_utils::{opt_py_to_serde, py_to_serde};
use crate::errors::{core_to_py, display_to_py, type_error};
use finstack_quant_valuations::instruments::cashflow_export::InstrumentCashflowEnvelope;
use finstack_quant_valuations::instruments::pricing_overrides::MetricPricingOverrides;
use finstack_quant_valuations::metrics::risk::{MarketHistory, MarketScenario};
use finstack_quant_valuations::pricer::{ParsedInstrument, PriceExtras};
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "MetricPricingOverrides")]
#[pyclass(
    name = "MetricPricingOverrides",
    module = "finstack_quant.valuations.instruments",
    frozen,
    eq,
    skip_from_py_object
)]
#[derive(Clone, PartialEq)]
pub(crate) struct PyMetricPricingOverrides {
    pub(crate) inner: MetricPricingOverrides,
}

#[pymethods]
impl PyMetricPricingOverrides {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "MetricPricingOverrides.__init__")]
    #[new]
    #[pyo3(signature = (*, bump_config=None, theta_period=None, breakeven_config=None, bond_risk_basis=None, theta_day_basis=None, var_config=None))]
    #[pyo3(
        text_signature = "(*, bump_config=None, theta_period=None, breakeven_config=None, bond_risk_basis=None, theta_day_basis=None, var_config=None)"
    )]
    fn new(
        py: Python<'_>,
        bump_config: Option<&Bound<'_, PyAny>>,
        theta_period: Option<&Bound<'_, PyAny>>,
        breakeven_config: Option<&Bound<'_, PyAny>>,
        bond_risk_basis: Option<&str>,
        theta_day_basis: Option<&str>,
        var_config: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        let theta_period = match theta_period {
            Some(value) if !value.is_none() => {
                Some(crate::bindings::core::dates::tenor::extract_tenor(value)?)
            }
            _ => None,
        };
        let inner = MetricPricingOverrides {
            bump_config: opt_py_to_serde(py, bump_config, "bump_config")?.unwrap_or_default(),
            theta_period,
            breakeven_config: opt_py_to_serde(py, breakeven_config, "breakeven_config")?,
            bond_risk_basis: bond_risk_basis
                .map(|name| parse_label(name, "bond_risk_basis"))
                .transpose()?,
            theta_day_basis: theta_day_basis
                .map(|name| parse_label(name, "theta_day_basis"))
                .transpose()?,
            var_config: opt_py_to_serde(py, var_config, "var_config")?,
        };
        inner.validate().map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "MetricPricingOverrides.bump_config")]
    #[getter]
    fn bump_config<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.bump_config)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "MetricPricingOverrides.breakeven_config")]
    #[getter]
    fn breakeven_config<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .breakeven_config
            .as_ref()
            .map(|cfg| serde_to_py(py, cfg))
            .transpose()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "MetricPricingOverrides.bond_risk_basis")]
    #[getter]
    fn bond_risk_basis(&self) -> PyResult<Option<String>> {
        self.inner.bond_risk_basis.as_ref().map(label).transpose()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "MetricPricingOverrides.theta_day_basis")]
    #[getter]
    fn theta_day_basis(&self) -> PyResult<Option<String>> {
        self.inner.theta_day_basis.as_ref().map(label).transpose()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "MetricPricingOverrides.var_config")]
    #[getter]
    fn var_config<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .var_config
            .as_ref()
            .map(|cfg| serde_to_py(py, cfg))
            .transpose()
    }

    fn __repr__(&self) -> PyResult<String> {
        let quoted = |value: &Option<String>| match value {
            Some(s) => format!("'{s}'"),
            None => "None".to_string(),
        };
        let json_or_none = |value: Option<serde_json::Value>| match value {
            Some(v) => v.to_string(),
            None => "None".to_string(),
        };
        let bump = if self.inner.bump_config.is_empty() {
            "None".to_string()
        } else {
            serde_json::to_value(&self.inner.bump_config)
                .map_err(display_to_py)?
                .to_string()
        };
        Ok(format!(
            "MetricPricingOverrides(bump_config={}, theta_period={}, breakeven_config={}, bond_risk_basis={}, theta_day_basis={}, var_config={})",
            bump,
            quoted(&self.inner.theta_period.map(|period| period.to_string())),
            json_or_none(
                self.inner
                    .breakeven_config
                    .as_ref()
                    .map(serde_json::to_value)
                    .transpose()
                    .map_err(display_to_py)?
            ),
            quoted(&self.bond_risk_basis()?),
            quoted(&self.theta_day_basis()?),
            json_or_none(
                self.inner
                    .var_config
                    .as_ref()
                    .map(serde_json::to_value)
                    .transpose()
                    .map_err(display_to_py)?
            ),
        ))
    }
}

crate::bindings::macros::py_getters!(PyMetricPricingOverrides |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "MetricPricingOverrides.theta_period")]
    theta_period -> Option<crate::bindings::core::dates::tenor::PyTenor> =
        s.inner.theta_period.map(crate::bindings::core::dates::tenor::PyTenor::from_inner);
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "MarketHistory")]
#[pyclass(
    name = "MarketHistory",
    module = "finstack_quant.valuations.instruments",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub(crate) struct PyMarketHistory {
    pub(crate) inner: MarketHistory,
}

#[pymethods]
impl PyMarketHistory {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "MarketHistory.__init__")]
    #[new]
    #[pyo3(text_signature = "(base_date, window_days, scenarios)")]
    fn new(
        py: Python<'_>,
        base_date: &Bound<'_, PyAny>,
        window_days: u32,
        scenarios: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        let base_date = crate::bindings::date_utils::py_to_date(base_date)?;
        let scenarios: Vec<MarketScenario> = py_to_serde(py, scenarios, "scenarios")?;
        Ok(Self {
            inner: MarketHistory::new(base_date, window_days, scenarios),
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
            "MarketHistory(base_date={}, window_days={}, scenarios=<{} items>)",
            self.inner.base_date,
            self.inner.window_days,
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

crate::bindings::macros::py_getters!(PyMarketHistory |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "MarketHistory.window_days")]
    window_days -> u32 = s.inner.window_days;
});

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
/// * `py` - GIL token used for ``json.dumps`` on dict inputs.
/// * `obj` - A typed ``MetricPricingOverrides`` or a dict of override
///   fields; unknown fields are rejected.
pub(crate) fn metric_pricing_overrides_from_py(
    py: Python<'_>,
    obj: &Bound<'_, PyAny>,
) -> PyResult<MetricPricingOverrides> {
    if let Ok(typed) = obj.cast::<PyMetricPricingOverrides>() {
        return Ok(typed.borrow().inner.clone());
    }
    py_to_serde(py, obj, "metric_pricing_overrides")
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "PriceExtras")]
#[pyclass(
    name = "PriceExtras",
    module = "finstack_quant.valuations.instruments",
    frozen,
    skip_from_py_object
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
    #[pyo3(signature = (*, metric_pricing_overrides=None, instrument_pricing_overrides=None, market_history=None, explain=false, config=None))]
    fn new(
        py: Python<'_>,
        metric_pricing_overrides: Option<&Bound<'_, PyDict>>,
        instrument_pricing_overrides: Option<&Bound<'_, PyDict>>,
        market_history: Option<&PyMarketHistory>,
        explain: bool,
        config: Option<PyRef<'_, PyFinstackConfig>>,
    ) -> PyResult<Self> {
        let metric_pricing_overrides = metric_pricing_overrides
            .map(|value| py_to_serde(py, value.as_any(), "metric_pricing_overrides"))
            .transpose()?;
        let instrument_pricing_overrides = instrument_pricing_overrides
            .map(|value| py_to_serde(py, value.as_any(), "instrument_pricing_overrides"))
            .transpose()?;
        Ok(Self {
            inner: PriceExtras {
                metric_pricing_overrides,
                instrument_pricing_overrides,
                market_history: market_history.map(|history| history.inner.clone()),
                explain,
                config: config.map(|config| config.inner.clone()),
            },
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "PriceExtras.config")]
    #[getter]
    fn config(&self) -> Option<PyFinstackConfig> {
        self.inner
            .config
            .clone()
            .map(|inner| PyFinstackConfig { inner })
    }
}

crate::bindings::macros::py_getters!(PyPriceExtras |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "PriceExtras.explain")]
    explain -> bool = s.inner.explain;
});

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
    let instrument = prepare_instrument(py, instrument, &extras)?;
    price_prepared(py, instrument, market, as_of, model, metrics, extras)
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
    let instrument = prepare_instrument(py, instrument, &extras)?;
    let market = market.inner.clone();
    let as_of = crate::bindings::date_utils::extract_date_iso(as_of)?;
    let model = model.to_owned();
    let pairs = py
        .detach(move || {
            finstack_quant_valuations::pricer::standard_option_greeks(
                &instrument,
                &market,
                &as_of,
                &model,
                extras
                    .pricing_options(finstack_quant_calibration::recalibration::pricing_options()),
            )
        })
        .map_err(core_to_py)?;
    let out = PyDict::new(py);
    for (metric, value) in pairs {
        out.set_item(metric, value)?;
    }
    Ok(out)
}

/// Prepare a typed instrument or envelope with the request's pricing patches.
fn prepare_instrument(
    py: Python<'_>,
    instrument: &Bound<'_, PyAny>,
    extras: &PriceExtras,
) -> PyResult<ParsedInstrument> {
    let overrides = extras.metric_pricing_overrides_json().map_err(core_to_py)?;
    let instrument = extract_instrument(instrument)?;
    py.detach(|| {
        instrument.into_parsed(
            overrides.as_deref(),
            extras.instrument_pricing_overrides.as_ref(),
        )
    })
    .map_err(core_to_py)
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
    // Parse the instrument before the market so instrument errors surface first.
    let instrument = extract_instrument(instrument)?;
    let instrument = py
        .detach(move || instrument.into_parsed(None, None))
        .map_err(core_to_py)?;
    let market = market.inner.clone();
    let as_of = crate::bindings::date_utils::extract_date_iso(as_of)?;
    let model = model.to_owned();
    py.detach(move || {
        finstack_quant_valuations::instruments::cashflow_export::instrument_cashflows(
            instrument.as_instrument(),
            &market,
            &as_of,
            &model,
        )
        .map_err(core_to_py)
    })
    .map(|inner| PyInstrumentCashflowEnvelope { inner })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "InstrumentCashflowEnvelope")]
#[pyclass(
    name = "InstrumentCashflowEnvelope",
    module = "finstack_quant.valuations.instruments",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub(crate) struct PyInstrumentCashflowEnvelope {
    pub(crate) inner: InstrumentCashflowEnvelope,
}

#[pymethods]
impl PyInstrumentCashflowEnvelope {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "InstrumentCashflowEnvelope.as_of")]
    #[getter]
    fn as_of<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::date_utils::date_to_py(py, self.inner.as_of)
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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "InstrumentCashflowEnvelope.flows")]
    #[getter]
    fn flows<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.flows)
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

crate::bindings::macros::wire_methods!(
    PyInstrumentCashflowEnvelope,
    InstrumentCashflowEnvelope,
    "InstrumentCashflowEnvelope",
    module = "finstack_quant.valuations.instruments._pricing"
);

crate::bindings::macros::py_getters!(PyInstrumentCashflowEnvelope |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "InstrumentCashflowEnvelope.instrument_id")]
    instrument_id -> String = s.inner.instrument_id.clone();

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "InstrumentCashflowEnvelope.currency")]
    currency -> String = s.inner.currency.to_string();

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "InstrumentCashflowEnvelope.model")]
    model -> String = s.inner.model.clone();

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "InstrumentCashflowEnvelope.discount_curve_id")]
    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "InstrumentCashflowEnvelope.credit_curve_id")]
    credit_curve_id -> Option<String> = s.inner.credit_curve_id.as_ref().map(ToString::to_string);

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "InstrumentCashflowEnvelope.recovery_rate")]
    recovery_rate -> Option<f64> = s.inner.recovery_rate;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "InstrumentCashflowEnvelope.scenario_price_shock_decimal")]
    scenario_price_shock_decimal -> Option<f64> = s.inner.scenario_price_shock_decimal;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "InstrumentCashflowEnvelope.total_pv")]
    total_pv -> f64 = s.inner.total_pv;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._pricing", "InstrumentCashflowEnvelope.reconciles_with_base_value")]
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
    m.add_class::<PyInstrumentCashflowEnvelope>()?;
    m.add_function(pyo3::wrap_pyfunction!(instrument_cashflows, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(price_instrument, m)?)?;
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
    "instrument_cashflows",
    "list_models",
    "list_models_grouped",
    "list_standard_metrics",
    "list_standard_metrics_grouped",
    "metrics_for_instrument",
    "price_driver_fields",
    "price_instrument",
    "standard_deal_families",
    "standard_option_greeks",
];

/// Price a prepared instrument after host market/date conversion.
///
/// `extras` supplies the market history and the `explain` flag; its
/// metric-pricing override patch was already merged into `instrument`.
pub(crate) fn price_prepared(
    py: Python<'_>,
    instrument: ParsedInstrument,
    market: PyRef<'_, PyMarketContext>,
    as_of: &Bound<'_, PyAny>,
    model: &str,
    metrics: Option<Vec<String>>,
    extras: PriceExtras,
) -> PyResult<PyValuationResult> {
    let market = market.inner.clone();
    let as_of = crate::bindings::date_utils::extract_date_iso(as_of)?;
    let model = model.to_owned();
    let metrics = metrics.unwrap_or_default();
    let inner = py
        .detach(move || {
            finstack_quant_valuations::pricer::price_instrument(
                &instrument,
                &market,
                &as_of,
                &model,
                &metrics,
                None,
                extras
                    .pricing_options(finstack_quant_calibration::recalibration::pricing_options()),
            )
        })
        .map_err(core_to_py)?;
    Ok(PyValuationResult { inner })
}
