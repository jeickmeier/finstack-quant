use super::super::macros::py_py_getters;
use super::super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::extract::label;
use crate::bindings::extract::parse_label;
use pyo3::prelude::*;

use crate::bindings::cashflows::builder::specs::{
    PyDefaultModelSpec, PyPrepaymentModelSpec, PyRecoveryModelSpec,
};
use crate::bindings::core::dates::tenor::PyTenor;
use crate::bindings::core::math::compounding::{PyCompounding, extract_compounding};
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::json_bridge::extract_typed_or_serde;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::valuations::convert::{attributes_from_py, typed_list_from_py};
use crate::errors::core_to_py;
use finstack_quant_core::dates::BusinessDayConvention;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations::instruments::fixed_income::structured_credit::{
    CreditModelConfig, DealFees, DealType, LossAllocationPolicy, LossRecognition, MarketConditions,
    Metadata, StructuredCredit, TrancheDraw, TrancheReadvance, WaterfallRules,
};

use super::{
    PyAssetPool, PyCallAssumption, PyCoverageRules, PyEquityMetrics, PyHedgeSwap, PySimulationRun,
    PyStochasticPricingResult, PyTrancheStructure, PyWaterfall,
};

use crate::bindings::core::market_data::context::PyMarketContext;
use finstack_quant_valuations::instruments::fixed_income::structured_credit::StructuredCreditBuilder;

py_typed_instrument!(
    PyStructuredCredit("StructuredCredit"),
    StructuredCredit,
    PyStructuredCreditBuilder("StructuredCreditBuilder"),
    StructuredCreditBuilder,
    module = "finstack_quant.valuations.instruments._structured_credit.deal",
    seed = StructuredCredit::builder(),
    instrument_expiry,
    example,
);

#[pymethods]
impl PyStructuredCredit {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.deal", "StructuredCredit.new_standard")]
    #[staticmethod]
    #[pyo3(text_signature = "(deal_type, params)")]
    fn new_standard(
        deal_type: &str,
        params: PyRef<'_, super::PyStandardDealParams>,
    ) -> PyResult<Self> {
        let deal_type = parse_label::<DealType>(deal_type, "DealType")?;
        StructuredCredit::new_standard(deal_type, params.inner.clone())
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.deal", "StructuredCredit.price_stochastic")]
    #[pyo3(signature = (market, as_of, num_paths=None, antithetic=None,capture=None))]
    fn price_stochastic(
        &self,
        py: Python<'_>,
        market: PyRef<'_, PyMarketContext>,
        as_of: &Bound<'_, PyAny>,
        num_paths: Option<usize>,
        antithetic: Option<bool>,
        capture: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<PyStochasticPricingResult> {
        let capture = crate::bindings::json_bridge::opt_py_to_serde(py, capture, "CaptureRequest")?;
        let market = &market.inner;
        let as_of = py_to_date(as_of)?;
        let inner = py
            .detach(|| {
                self.inner
                    .price_stochastic(market, as_of, num_paths, antithetic, capture.as_ref())
            })
            .map_err(core_to_py)?;
        Ok(PyStochasticPricingResult { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.deal", "StructuredCredit.run_simulation")]
    #[pyo3(text_signature = "($self, market, as_of)")]
    fn run_simulation(
        &self,
        py: Python<'_>,
        market: PyRef<'_, PyMarketContext>,
        as_of: &Bound<'_, PyAny>,
    ) -> PyResult<PySimulationRun> {
        let market = &market.inner;
        let as_of = py_to_date(as_of)?;
        let inner = py
            .detach(|| self.inner.run_simulation(market, as_of))
            .map_err(core_to_py)?;
        Ok(PySimulationRun { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.deal", "StructuredCredit.with_standard_fees")]
    #[pyo3(text_signature = "($self)")]
    fn with_standard_fees(&self) -> PyResult<Self> {
        self.inner
            .clone()
            .with_standard_fees()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.deal", "StructuredCredit.create_waterfall")]
    #[pyo3(text_signature = "($self)")]
    fn create_waterfall(&self) -> PyResult<PyWaterfall> {
        let inner = self.inner.create_waterfall().map_err(core_to_py)?;
        Ok(PyWaterfall { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.deal", "StructuredCredit.equity_metrics")]
    #[pyo3(text_signature = "($self, tranche_id, market, as_of, purchase_price_pct)")]
    fn equity_metrics(
        &self,
        py: Python<'_>,
        tranche_id: &str,
        market: PyRef<'_, PyMarketContext>,
        as_of: &Bound<'_, PyAny>,
        purchase_price_pct: f64,
    ) -> PyResult<PyEquityMetrics> {
        let market = &market.inner;
        let as_of = py_to_date(as_of)?;
        let inner = py
            .detach(|| {
                self.inner
                    .equity_metrics(tranche_id, market, as_of, purchase_price_pct)
            })
            .map_err(core_to_py)?;
        Ok(PyEquityMetrics { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.deal", "StructuredCredit.disable_stochastic")]
    #[pyo3(text_signature = "($self)")]
    fn disable_stochastic(&self) -> Self {
        let mut deal = self.inner.clone();
        deal.disable_stochastic();
        Self { inner: deal }
    }
}

py_getters!(PyStructuredCredit("StructuredCredit", module = "finstack_quant.valuations.instruments._structured_credit.deal") |s| {
    deal_type -> PyResult<String> = label(&s.inner.deal_type);

    pool -> PyAssetPool = PyAssetPool { inner: s.inner.pool.clone() };

    tranches -> PyTrancheStructure = PyTrancheStructure { inner: s.inner.tranches.clone() };

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    quote_compounding -> PyCompounding = PyCompounding::from_inner(s.inner.quote_compounding);

    frequency -> PyTenor = PyTenor { inner: s.inner.frequency };

    business_day_convention -> PyResult<Option<String>> =
        s.inner.business_day_convention.as_ref().map(label).transpose();

    calendar_id -> Option<String> = s.inner.calendar_id.as_ref().map(ToString::to_string);

    hedge_swaps -> Vec<PyHedgeSwap> = s.inner
        .hedge_swaps
        .iter()
        .map(|hedge| PyHedgeSwap { inner: hedge.clone() })
        .collect();

    prepayment_spec -> PyPrepaymentModelSpec =
        PyPrepaymentModelSpec { inner: s.inner.credit_model.prepayment_spec.clone() };

    default_spec -> PyDefaultModelSpec =
        PyDefaultModelSpec { inner: s.inner.credit_model.default_spec.clone() };

    recovery_spec -> PyRecoveryModelSpec =
        PyRecoveryModelSpec { inner: s.inner.credit_model.recovery_spec.clone() };

    cleanup_call_decimal -> Option<f64> = s.inner.cleanup_call_decimal;

    call_assumption -> Option<PyCallAssumption> =
        s.inner.call_assumption.clone().map(|inner| PyCallAssumption { inner });

    liquidation_price_pct -> Option<f64> = s.inner.liquidation_price_pct;

    principal_covers_senior_interest -> Option<bool> = s.inner.principal_covers_senior_interest;

    coverage_rules -> Option<PyCoverageRules> =
        s.inner.coverage_rules.clone().map(|inner| PyCoverageRules { inner });

    waterfall -> Option<PyWaterfall> = s.inner.waterfall.clone().map(|inner| PyWaterfall { inner });

    is_stochastic -> bool = s.inner.is_stochastic();

    effective_loss_allocation -> PyResult<String> =
        label(&s.inner.effective_loss_allocation().map_err(core_to_py)?);

    effective_loss_recognition -> PyResult<String> =
        label(&s.inner.effective_loss_recognition().map_err(core_to_py)?);

    effective_principal_covers_senior_interest -> bool =
        s.inner.effective_principal_covers_senior_interest();

    loss_allocation -> PyResult<Option<String>> = s.inner.loss_allocation.as_ref().map(label).transpose();

    loss_recognition -> PyResult<Option<String>> = s.inner.loss_recognition.as_ref().map(label).transpose();

    factor_mean_reversion -> Option<f64> = s.inner.credit_model.factor_mean_reversion;

    include_same_day_cashflows -> bool = s.inner.include_same_day_cashflows;

    stochastic_seed -> Option<u64> = s.inner.stochastic_seed;

    compute_draw_spread_attribution -> bool = s.inner.compute_draw_spread_attribution;

    zero_z_spread_cs01 -> bool = s.inner.zero_z_spread_cs01;
});

py_builder_setters!(PyStructuredCreditBuilder("StructuredCreditBuilder", module = "finstack_quant.valuations.instruments._structured_credit.deal") |slf| {
    id(value: &str) => |b| b.id(InstrumentId::new(value.to_string()));
    deal_type(value: &str) {
        let deal_type: DealType = parse_label(value, "deal_type")?;
    } => |b| b.deal_type(deal_type);
    pool(value: PyRef<'_, PyAssetPool>) => |b| b.pool(value.inner.clone());
    tranches(value: PyRef<'_, PyTrancheStructure>) => |b| b.tranches(value.inner.clone());
    closing_date(value: &Bound<'_, PyAny>) {
        let date = py_to_date(value)?;
    } => |b| b.closing_date(date);
    first_payment_date(value: &Bound<'_, PyAny>) {
        let date = py_to_date(value)?;
    } => |b| b.first_payment_date(date);
    quote_settlement_date(value: &Bound<'_, PyAny>) {
        let date = py_to_date(value)?;
    } => |b| b.quote_settlement_date(date);
    maturity(value: &Bound<'_, PyAny>) {
        let date = py_to_date(value)?;
    } => |b| b.maturity(date);
    quote_compounding(value: &Bound<'_, PyAny>) {
        let compounding = extract_compounding(value)?;
    } => |b| b.quote_compounding(compounding);
    frequency(value: &Bound<'_, PyAny>) {
        let frequency = crate::bindings::core::dates::tenor::extract_tenor(value)?;
    } => |b| b.frequency(frequency);
    calendar_id(value: &str) => |b| b.calendar_id(value.into());
    business_day_convention(value: &str) {
        let business_day_convention: BusinessDayConvention =
            value.parse().map_err(crate::errors::core_to_py)?;
    } => |b| b.business_day_convention(business_day_convention);
    discount_curve_id(value: &str) => |b| b.discount_curve_id(CurveId::new(value.to_string()));
    market_conditions(py: Python<'_>, value: &Bound<'_, PyAny>) {
        let market_conditions: MarketConditions =
            crate::bindings::json_bridge::py_to_serde(py, value, "market_conditions")?;
    } => |b| b.market_conditions(market_conditions);
    waterfall_rules(py: Python<'_>, value: &Bound<'_, PyAny>) {
        let waterfall_rules: WaterfallRules =
            crate::bindings::json_bridge::py_to_serde(py, value, "waterfall_rules")?;
    } => |b| b.waterfall_rules(waterfall_rules);
    fees(py: Python<'_>, value: &Bound<'_, PyAny>) {
        let fees: DealFees = crate::bindings::json_bridge::py_to_serde(py, value, "fees")?;
    } => |b| b.fees(fees);
    credit_model(py: Python<'_>, value: &Bound<'_, PyAny>) {
        let converted: CreditModelConfig =
            crate::bindings::json_bridge::py_to_serde(py, value, "credit_model")?;
    } => |b| b.credit_model(converted);
    prepayment_spec(value: &Bound<'_, PyAny>) {
        let spec =
            extract_typed_or_serde(value, "prepayment_spec", |spec: &PyPrepaymentModelSpec| {
                spec.inner.clone()
            })?;
    } => |b| b.prepayment_spec(spec);
    default_spec(value: &Bound<'_, PyAny>) {
        let spec = extract_typed_or_serde(value, "default_spec", |spec: &PyDefaultModelSpec| {
            spec.inner.clone()
        })?;
    } => |b| b.default_spec(spec);
    recovery_spec(value: &Bound<'_, PyAny>) {
        let spec = extract_typed_or_serde(value, "recovery_spec", |spec: &PyRecoveryModelSpec| {
            spec.inner.clone()
        })?;
    } => |b| b.recovery_spec(spec);
    stochastic_prepay_spec(py: Python<'_>, value: &Bound<'_, PyAny>) {
        let converted =
            crate::bindings::json_bridge::py_to_serde(py, value, "stochastic_prepay_spec")?;
    } => |b| b.stochastic_prepay_spec(converted);
    stochastic_default_spec(py: Python<'_>, value: &Bound<'_, PyAny>) {
        let converted =
            crate::bindings::json_bridge::py_to_serde(py, value, "stochastic_default_spec")?;
    } => |b| b.stochastic_default_spec(converted);
    stochastic_recovery_spec(py: Python<'_>, value: &Bound<'_, PyAny>) {
        let converted =
            crate::bindings::json_bridge::py_to_serde(py, value, "stochastic_recovery_spec")?;
    } => |b| b.stochastic_recovery_spec(converted);
    correlation_structure(py: Python<'_>, value: &Bound<'_, PyAny>) {
        let converted =
            crate::bindings::json_bridge::py_to_serde(py, value, "correlation_structure")?;
    } => |b| b.correlation_structure(converted);
    delinquency(py: Python<'_>, value: &Bound<'_, PyAny>) {
        let converted: finstack_quant_valuations::instruments::fixed_income::structured_credit::DelinquencyModel =
            crate::bindings::json_bridge::py_to_serde(py, value, "delinquency")?;
    } => |b| b.delinquency(converted);
    card(py: Python<'_>, value: &Bound<'_, PyAny>) {
        let converted: finstack_quant_valuations::instruments::fixed_income::structured_credit::CardPortfolioSpec =
            crate::bindings::json_bridge::py_to_serde(py, value, "card")?;
    } => |b| b.card(converted);
    coverage_triggers(py: Python<'_>, value: &Bound<'_, PyAny>) {
        let converted: Vec<finstack_quant_valuations::instruments::fixed_income::structured_credit::CoverageTestSpec> =
            crate::bindings::json_bridge::py_to_serde(py, value, "coverage_triggers")?;
    } => |b| b.coverage_triggers(converted);
    coverage_rules(value: &Bound<'_, PyAny>) {
        let rules = extract_typed_or_serde(value, "coverage_rules", |rules: &PyCoverageRules| {
            rules.inner.clone()
        })?;
    } => |b| b.coverage_rules(rules);
    call_assumption(value: &Bound<'_, PyAny>) {
        let assumption = extract_typed_or_serde(
            value, "call_assumption", |assumption: &PyCallAssumption| assumption.inner.clone(),
        )?;
    } => |b| b.call_assumption(assumption);
    waterfall(value: &Bound<'_, PyAny>) {
        let waterfall = extract_typed_or_serde(value, "waterfall", |waterfall: &PyWaterfall| {
            waterfall.inner.clone()
        })?;
    } => |b| b.waterfall(waterfall);
    hedge_swaps(py: Python<'_>, value: &Bound<'_, PyAny>) {
        let hedges = typed_list_from_py(py, value, "hedge_swaps", |hedge: &PyHedgeSwap| {
            hedge.inner.clone()
        })?;
    } => |b| b.hedge_swaps(hedges);
    cleanup_call_decimal(value: f64) => |b| b.cleanup_call_decimal(value);
    liquidation_price_pct(value: f64) => |b| b.liquidation_price_pct(value);
    loss_allocation(value: &str) {
        let policy: LossAllocationPolicy = parse_label(value, "loss_allocation")?;
    } => |b| b.loss_allocation(policy);
    tranche_draws(py: Python<'_>, value: &Bound<'_, PyAny>) {
        let draws: Vec<TrancheDraw> =
            crate::bindings::json_bridge::py_to_serde(py, value, "tranche_draws")?;
    } => |b| b.tranche_draws(draws);
    tranche_readvance(py: Python<'_>, value: &Bound<'_, PyAny>) {
        let spec: TrancheReadvance =
            crate::bindings::json_bridge::py_to_serde(py, value, "tranche_readvance")?;
    } => |b| b.tranche_readvance(spec);
    loss_recognition(value: &str) {
        let timing: LossRecognition = parse_label(value, "loss_recognition")?;
    } => |b| b.loss_recognition(timing);
    principal_covers_senior_interest(value: bool) => |b| b.principal_covers_senior_interest(value);
    starter_profile(py: Python<'_>, value: &Bound<'_, PyAny>) {
        let profile: finstack_quant_valuations::instruments::fixed_income::structured_credit::StarterProfileProvenance =
            crate::bindings::json_bridge::py_to_serde(py, value, "starter_profile")?;
    } => |b| b.starter_profile(profile);
    include_same_day_cashflows(value: bool) => |b| b.include_same_day_cashflows(value);
    stochastic_seed(value: u64) => |b| b.stochastic_seed(value);
    compute_draw_spread_attribution(value: bool) => |b| b.compute_draw_spread_attribution(value);
    zero_z_spread_cs01(value: bool) => |b| b.zero_z_spread_cs01(value);
    deal_metadata(py: Python<'_>, value: &Bound<'_, PyAny>) {
        let metadata: Metadata =
            crate::bindings::json_bridge::py_to_serde(py, value, "deal_metadata")?;
    } => |b| b.deal_metadata(metadata);
    attributes(value: &Bound<'_, PyAny>) {
        let attributes = attributes_from_py(value)?;
    } => |b| b.attributes(attributes);
});

py_py_getters!(PyStructuredCredit("StructuredCredit", module = "finstack_quant.valuations.instruments._structured_credit.deal") |s, py, 'py| {
    closing_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.closing_date);
    first_payment_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.first_payment_date);
    quote_settlement_date -> PyResult<Option<Bound<'py, PyAny>>> = {
        crate::bindings::date_utils::opt_date_to_py(py, s.inner
            .quote_settlement_date)
    };
    maturity -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.maturity);
    credit_model -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.credit_model);
    stochastic_prepay_spec -> PyResult<Option<Bound<'py, PyAny>>> = {
        crate::bindings::json_bridge::opt_serde_to_py(py, s.inner
            .credit_model
            .stochastic_prepay_spec
            .as_ref())
    };
    stochastic_default_spec -> PyResult<Option<Bound<'py, PyAny>>> = {
        crate::bindings::json_bridge::opt_serde_to_py(py, s.inner
            .credit_model
            .stochastic_default_spec
            .as_ref())
    };
    stochastic_recovery_spec -> PyResult<Option<Bound<'py, PyAny>>> = {
        crate::bindings::json_bridge::opt_serde_to_py(py, s.inner
            .credit_model
            .stochastic_recovery_spec
            .as_ref())
    };
    correlation_structure -> PyResult<Option<Bound<'py, PyAny>>> = {
        crate::bindings::json_bridge::opt_serde_to_py(py, s.inner
            .credit_model
            .correlation_structure
            .as_ref())
    };
    delinquency -> PyResult<Option<Bound<'py, PyAny>>> = {
        crate::bindings::json_bridge::opt_serde_to_py(py, s.inner
            .credit_model
            .delinquency
            .as_ref())
    };
    card -> PyResult<Option<Bound<'py, PyAny>>> = {
        crate::bindings::json_bridge::opt_serde_to_py(py, s.inner
            .credit_model
            .card
            .as_ref())
    };
    market_conditions -> PyResult<Option<Bound<'py, PyAny>>> = {
        crate::bindings::json_bridge::opt_serde_to_py(py, s.inner.market_conditions.as_ref())
    };
    deal_metadata -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.deal_metadata);
    fees -> PyResult<Option<Bound<'py, PyAny>>> = {
        crate::bindings::json_bridge::opt_serde_to_py(py, s.inner
            .fees
            .as_ref())
    };
    coverage_triggers -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.coverage_triggers);
    tranche_draws -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.tranche_draws);
    tranche_readvance -> PyResult<Option<Bound<'py, PyAny>>> = {
        crate::bindings::json_bridge::opt_serde_to_py(py, s.inner
            .tranche_readvance
            .as_ref())
    };
    waterfall_rules -> PyResult<Option<Bound<'py, PyAny>>> = {
        crate::bindings::json_bridge::opt_serde_to_py(py, s.inner
            .waterfall_rules
            .as_ref())
    };
    starter_profile -> PyResult<Option<Bound<'py, PyAny>>> = {
        crate::bindings::json_bridge::opt_serde_to_py(py, s.inner
            .starter_profile
            .as_ref())
    };
});
