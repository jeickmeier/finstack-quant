//! Top-level attribution request and public entry points ([`attribute_pnl`], [`pnl_bridge`]).

use crate::{
    AttributionMethod, CreditFactorDetailOptions, ExecutionPolicy, ModelParamsSnapshot,
    PnlAttribution, credit_decomposition, metrics_based, parallel, pnl_support, spec, taylor,
    translate_to_target_currency, waterfall,
};
use finstack_quant_core::config::{FinstackConfig, RoundingContext};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_factor::credit::hierarchy::CreditFactorModel;
use finstack_quant_valuations::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations::metrics::{MetricId, PeriodCash, collect_period_cash};
use finstack_quant_valuations::results::ValuationResult;
use std::sync::Arc;

/// Inputs shared by the repricing-based attribution methods.
///
/// Use [`AttributionRequest::new`] and struct-update syntax to opt into
/// parallel repricing. The result records which policy the engine used.
///
/// ```rust
/// use finstack_quant_attribution::{attribute_pnl, AttributionMethod, AttributionRequest, ExecutionPolicy};
/// use finstack_quant_core::{config::FinstackConfig, currency::Currency, money::Money};
/// use finstack_quant_core::market_data::{context::MarketContext, scalars::MarketScalar};
/// use finstack_quant_valuations::instruments::{equity::spot::Equity, Instrument};
/// use std::sync::Arc;
/// use time::macros::date;
///
/// let instrument: Arc<dyn Instrument> =
///     Arc::new(Equity::new("ABC", "ABC", Currency::USD, "USD").with_spot_id("ABC-SPOT"));
/// let market = |price: i64| MarketContext::new().insert_price(
///     "ABC-SPOT", MarketScalar::price(Money::from((price, Currency::USD))),
/// );
/// let (market_t0, market_t1) = (market(100), market(97));
/// let (t0, t1) = (date!(2025-01-15), date!(2025-01-16));
/// let config = FinstackConfig::default();
/// let request = AttributionRequest {
///     execution_policy: ExecutionPolicy::Parallel,
///     ..AttributionRequest::new(&instrument, &market_t0, &market_t1, t0, t1, &config)
/// };
/// let pnl = attribute_pnl(&AttributionMethod::Parallel, &request)?;
/// assert_eq!(pnl.meta.execution_policy, Some(ExecutionPolicy::Parallel));
/// assert_eq!(pnl.total_pnl, Money::from((-3_i64, Currency::USD)));
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
#[derive(Clone, Copy)]
pub struct AttributionRequest<'a> {
    /// Instrument to attribute (the T₁ instrument when model parameters moved).
    pub instrument: &'a Arc<dyn Instrument>,
    /// Opening market state.
    pub market_t0: &'a MarketContext,
    /// Closing market state.
    pub market_t1: &'a MarketContext,
    /// Opening valuation date.
    pub as_of_t0: Date,
    /// Closing valuation date.
    pub as_of_t1: Date,
    /// Finstack configuration (rounding context, sensitivity bump sizes).
    /// Taylor uses this rounding context and its own [`TaylorAttributionConfig`](crate::TaylorAttributionConfig)
    /// for numerical bump sizes.
    pub config: &'a FinstackConfig,
    /// Scheduling policy for independent factor repricings. Waterfall is
    /// always serial and stamps `Serial` regardless of this value.
    pub execution_policy: ExecutionPolicy,
    /// Fail closed: an attribution any method flags invalid (a factor that
    /// could not be priced or measured, a non-finite amount) is returned as an
    /// error instead of a result whose residual absorbed the failure.
    /// Waterfall also stops at the first factor it cannot isolate. Defaults to
    /// `true`; set `false` for diagnostic runs that must complete.
    pub strict_validation: bool,
    /// Parallel only: also compute the full cross-factor decomposition.
    pub full_cross_attribution: bool,
    /// Opening model-parameter snapshot; `None` takes parameters from
    /// `instrument`, so model-parameter P&L is zero.
    pub model_params_t0: Option<&'a ModelParamsSnapshot>,
    /// Credit-factor model for the per-issuer hierarchy detail: the
    /// waterfall and parallel methods reprice a cascade, the metrics-based
    /// and Taylor methods back-solve it from a measured CS01, and every
    /// method splits the carry into rates and credit parts.
    pub credit_factor_model: Option<&'a CreditFactorModel>,
    /// Detail options for the credit-factor cascade output.
    pub credit_factor_detail_options: &'a CreditFactorDetailOptions,
    /// Unscaled instrument values at `(T₀, T₁)` already priced by a portfolio
    /// engine; when `Some`, the two ordinary endpoint repricings are skipped.
    pub prepared_endpoints: Option<(Money, Money)>,
    /// Unscaled `(T₀, T₁)` valuations, the first with its requested metrics.
    /// The preparing portfolio owns the instrument and market identity.
    /// Simulated attribution checks the available registry stamps but cannot
    /// independently identify the priced market from a valuation result.
    pub prepared_measures: Option<(&'a ValuationResult, &'a ValuationResult)>,
    /// The closing market is a simulated horizon rather than a recorded close.
    /// A scenario roll publishes no closing prices, so a level the instrument
    /// observes inside the window (an averaging fixing, a barrier, an exercise
    /// spot) is held at its opening value in every reprice, and period cash is
    /// the opening projection. Defaults to `false`: observed levels come from
    /// the closing market and the instrument's own record.
    pub simulated_closing: bool,
    /// Admitted market at the end of an explicit scenario roll, before
    /// any shocks. Recorded closes and same-day shocks leave this absent.
    pub pre_shock: Option<&'a MarketContext>,
    /// Shared settlement evidence for scenario repricings. Leave unset:
    /// the simulated path prepares this once from the opening contract.
    #[doc(hidden)]
    pub settlement: Option<PeriodCash>,
    /// Reporting currency. When it differs from the instrument's pricing
    /// currency the result is translated with
    /// [`translate_to_target_currency`]; `None` reports in the pricing
    /// currency.
    pub target_currency: Option<Currency>,
    /// Absolute residual tolerance stamped into `meta.tolerance_abs`, in the
    /// result's reporting currency (`target_currency` when set); `None` keeps
    /// the method's default, translated with the result.
    pub tolerance_abs: Option<f64>,
    /// Residual tolerance in percent of absolute total P&L (0.1 for 0.1%).
    /// `None` keeps the method's default in `meta.tolerance_pct`.
    pub tolerance_pct: Option<f64>,
    /// Metrics-based only: the metrics to price at T₀. `None` prices the
    /// default menu narrowed to what the instrument supports, and drops the
    /// quote-space credit metrics with a note when that menu fails on a
    /// hazard curve that has no calibration recipe; a named metric is not
    /// narrowed and errors if it is inapplicable or fails.
    pub metrics: Option<&'a [MetricId]>,
    /// Options for both simulated endpoints, their factor repricings, and
    /// MetricsBased sensitivity requests. The request's `config` is attached.
    /// `None` selects the calibration crate's cached recalibration provider.
    pub pricing_options: Option<&'a PricingOptions>,
    /// Quote-replay cache shared by the repricing and Taylor methods. A
    /// batch over the same two markets passes one so its instruments reuse
    /// each other's curve recalibrations; `None` gives this attribution its
    /// own cache.
    pub recalibration:
        Option<&'a dyn finstack_quant_valuations::recalibration::RecalibrationProvider>,
}

impl<'a> AttributionRequest<'a> {
    /// Build a request with default optional fields: serial execution,
    /// strict waterfall validation, no cross-factor detail, no model-parameter
    /// snapshot, no credit-factor model, default detail options, no
    /// prepared endpoints, a recorded closing market, the pricing currency, the method's default
    /// tolerances, the default metric menu, the default pricing options and
    /// a recalibration cache of its own.
    ///
    /// # Arguments
    ///
    /// * `instrument` - Instrument to reprice at both dates and under every
    ///   factor restoration.
    /// * `market_t0` - Opening market state used for the T₀ value and factor
    ///   restorations.
    /// * `market_t1` - Closing market state used for the T₁ value.
    /// * `as_of_t0` - Opening valuation date.
    /// * `as_of_t1` - Closing valuation date; must not precede `as_of_t0`.
    /// * `config` - Finstack configuration whose rounding context is stamped
    ///   into the result and whose sensitivity extension sets bump sizes.
    #[must_use]
    pub fn new(
        instrument: &'a Arc<dyn Instrument>,
        market_t0: &'a MarketContext,
        market_t1: &'a MarketContext,
        as_of_t0: Date,
        as_of_t1: Date,
        config: &'a FinstackConfig,
    ) -> Self {
        Self {
            instrument,
            market_t0,
            market_t1,
            as_of_t0,
            as_of_t1,
            config,
            execution_policy: ExecutionPolicy::Serial,
            strict_validation: spec::DEFAULT_STRICT_VALIDATION,
            full_cross_attribution: false,
            model_params_t0: None,
            credit_factor_model: None,
            credit_factor_detail_options: &CreditFactorDetailOptions::DEFAULT,
            prepared_endpoints: None,
            prepared_measures: None,
            simulated_closing: false,
            pre_shock: None,
            settlement: None,
            target_currency: None,
            tolerance_abs: None,
            tolerance_pct: None,
            metrics: None,
            pricing_options: None,
            recalibration: None,
        }
    }
}

/// Run one attribution method on a request.
///
/// After the method runs, the result carries the request's rounding
/// context and tolerances and a freshly computed residual; with a
/// credit-factor model it gains the credit-factor detail and the
/// carry's rates/credit split, and with a `target_currency` it is
/// translated into that currency. [`AttributionSpec::execute`](crate::AttributionSpec::execute) and the
/// language bindings run this same pipeline.
///
/// # Arguments
///
/// * `method` - Attribution methodology. `MetricsBased` prices both endpoints
///   with `request.metrics` or the default metric menu the instrument
///   supports (without quote-space credit metrics, and with a note, when an
///   instrument hazard curve has no calibration recipe); call [`attribute_pnl_metrics_based`](crate::attribute_pnl_metrics_based) directly when the
///   [`finstack_quant_valuations::results::ValuationResult`]s are already priced.
/// * `request` - Instrument, market states, dates, configuration and the
///   optional overrides described on [`AttributionRequest`].
///
/// # Errors
///
/// Returns method-specific validation, market-data, repricing, currency and
/// FX-translation errors, and an error when the residual cannot be
/// computed (factor amounts in mixed currencies).
pub fn attribute_pnl(
    method: &AttributionMethod,
    request: &AttributionRequest<'_>,
) -> finstack_quant_core::Result<PnlAttribution> {
    if request.simulated_closing {
        return attribute_horizon(method, request).map(|result| result.attribution);
    }
    if request.settlement.is_some() || request.pre_shock.is_some() {
        return Err(finstack_quant_core::Error::Validation(
            "a recorded attribution cannot consume hypothetical settlements".into(),
        ));
    }
    attribute_request(method, request)
}

/// Native attribution and the product's signed period cash.
#[derive(Debug)]
pub struct HorizonAttribution {
    /// Full attribution with both instrument marks and their registry provenance.
    pub attribution: PnlAttribution,
    /// Signed period cash under the instrument's entitlement and cutoff rules.
    pub settlement_cash: Money,
}

/// Price a native scenario endpoint through the instrument's registered
/// valuation path. Verify the product's own date, model and override stamps.
///
/// # Arguments
///
/// * `instrument` - Contract at its embedded size and selected lifecycle state.
/// * `market` - Market snapshot at the effective valuation date.
/// * `as_of` - Required requested and effective civil date.
/// * `metrics` - Exact risk measures, empty for PV only.
/// * `options` - Elected model, configuration, registries and pricing services.
///
/// # Errors
///
/// Rejects valuation failures, incomplete metrics or inconsistent provenance.
pub fn price_horizon_endpoint(
    instrument: &dyn Instrument,
    market: &MarketContext,
    as_of: Date,
    metrics: &[MetricId],
    mut options: PricingOptions,
) -> finstack_quant_core::Result<ValuationResult> {
    options.retain_base_on_metric_failure = false;
    let model = options.model.unwrap_or_else(|| instrument.default_model());
    let result = instrument.price_with_metrics(market, as_of, metrics, options)?;
    validate_endpoint(&result, instrument, as_of, model)?;
    Ok(result)
}

fn validate_endpoint(
    result: &ValuationResult,
    instrument: &dyn Instrument,
    as_of: Date,
    model: finstack_quant_valuations::pricer::ModelKey,
) -> finstack_quant_core::Result<()> {
    use finstack_quant_core::Error;
    let overrides = instrument.get_scenario_pricing_overrides();
    if let Some(overrides) = overrides {
        overrides.validate()?;
    }
    let shock = overrides.and_then(|value| value.scenario_price_shock_decimal);
    if shock.is_some_and(|value| value < -1.0)
        || result.instrument_id != instrument.id()
        || result.as_of != as_of
        || !result.provenance.as_ref().is_some_and(|stamp| {
            stamp.model == model
                && stamp.requested_as_of == as_of
                && stamp.scenario_price_shock_decimal == shock
        })
    {
        return Err(Error::Validation(format!(
            "missing or mismatched endpoint provenance for {} under {model} on {as_of}",
            instrument.id()
        )));
    }
    if let Some(failure) = &result.metric_failure {
        return Err(Error::Validation(failure.message.clone()));
    }
    Ok(())
}

/// Price one fixed instrument under a simulated close, retaining settlement cash.
///
/// # Arguments
///
/// * `method` - Elected factor decomposition, including the Waterfall order
///   or Taylor sensitivity controls where applicable.
/// * `request` - Simulated opening and closing states on the native basis.
///   The executor prepares both endpoints and signed period cash.
///
/// # Errors
///
/// Rejects inconsistent request modes, missing prices, incomplete settlements,
/// mixed currencies, invalid decompositions and unreconciled endpoints.
pub fn attribute_horizon(
    method: &AttributionMethod,
    request: &AttributionRequest<'_>,
) -> finstack_quant_core::Result<HorizonAttribution> {
    use crate::factors::MarketRestoreFlags;
    use finstack_quant_core::Error;
    if !request.simulated_closing
        || request.settlement.is_some()
        || request.prepared_endpoints.is_some() != request.prepared_measures.is_some()
        || request.target_currency.is_some()
        || request.model_params_t0.is_some()
    {
        return Err(Error::Validation(
            "simulated attribution requires one native instrument and a consistent pair of endpoint stamps"
                .into(),
        ));
    }
    let (start, end) = (request.as_of_t0, request.as_of_t1);
    pnl_support::validate_attribution_period(start, end)?;
    let (opening, closing) = (request.market_t0, request.market_t1);
    let instrument = pnl_support::recorded_instrument(request.instrument, start);
    let deps = pnl_support::attribution_dependencies(instrument.as_ref(), opening)?;
    let pricing = metrics_based::engine::pricing_options(request);
    use std::borrow::Cow;
    let model = pricing.model.unwrap_or_else(|| instrument.default_model());
    let (before, note) = match request.prepared_measures {
        Some((before, after)) => {
            if request.prepared_endpoints != Some((before.value, after.value)) {
                return Err(Error::Validation(
                    "simulated endpoint values differ from prepared marks".into(),
                ));
            }
            validate_endpoint(before, instrument.as_ref(), start, model)?;
            (Cow::Borrowed(before), None)
        }
        None if matches!(method, AttributionMethod::MetricsBased) => {
            let (value, note) =
                metrics_based::engine::price_measures(request, instrument.as_ref(), &deps)?;
            (Cow::Owned(value), note)
        }
        None => (
            Cow::Owned(price_horizon_endpoint(
                instrument.as_ref(),
                opening,
                start,
                &[],
                pricing.clone(),
            )?),
            None,
        ),
    };
    let currency = before.value.currency();
    let cash = collect_period_cash(instrument.as_ref(), opening, start, end, currency)?;
    let after = match request.prepared_measures {
        Some((_, after)) => {
            validate_endpoint(after, instrument.as_ref(), end, model)?;
            Cow::Borrowed(after)
        }
        None => {
            let window =
                pnl_support::HorizonWindow::for_request(request, instrument.as_ref(), &deps);
            let state = window.closing_state(instrument.as_ref(), MarketRestoreFlags::empty())?;
            Cow::Owned(price_horizon_endpoint(
                state.as_deref().unwrap_or(instrument.as_ref()),
                closing,
                end,
                &[],
                pricing.clone(),
            )?)
        }
    };
    let mtm = after.value.checked_sub(before.value)?;
    let prepared = AttributionRequest {
        pricing_options: Some(&pricing),
        recalibration: request
            .recalibration
            .or(pricing.recalibration_provider.as_deref()),
        settlement: Some(cash),
        prepared_endpoints: Some((before.value, after.value)),
        prepared_measures: Some((&before, &after)),
        ..*request
    };
    let mut result = attribute_request(method, &prepared)?;
    if request.prepared_measures.is_none() && matches!(method, AttributionMethod::MetricsBased) {
        result.meta.num_repricings += 2;
    }
    if let Some(note) = note {
        result.meta.notes.push(note);
    }
    if result.pv_t0 != Some(before.value)
        || result.pv_t1 != Some(after.value)
        || result.mark_to_market_pnl != Some(mtm)
        || result.total_pnl != mtm.checked_add(cash.total)?
    {
        return Err(Error::Validation(
            "simulated attribution does not reconcile to instrument marks and period cash".into(),
        ));
    }
    result.meta.opening_provenance = before.provenance.clone().map(Box::new);
    result.meta.closing_provenance = after.provenance.clone().map(Box::new);
    Ok(HorizonAttribution {
        attribution: result,
        settlement_cash: cash.total,
    })
}

fn attribute_request(
    method: &AttributionMethod,
    request: &AttributionRequest<'_>,
) -> finstack_quant_core::Result<PnlAttribution> {
    pnl_support::validate_attribution_period(request.as_of_t0, request.as_of_t1)?;
    if let Some(model) = request.credit_factor_model {
        model.validate()?;
    }
    // Methods hold the opening instrument and restate it at the closing date.
    let instrument = pnl_support::recorded_instrument(request.instrument, request.as_of_t0);
    let request = &AttributionRequest {
        instrument: &instrument,
        ..*request
    };
    let mut attribution = match method {
        AttributionMethod::Parallel => parallel::attribute_pnl_parallel(request)?,
        AttributionMethod::Waterfall(order) => {
            waterfall::attribute_pnl_waterfall(request, order.clone())?
        }
        AttributionMethod::Taylor(taylor_config) => {
            taylor::attribute_pnl_taylor(request, taylor_config)?
        }
        AttributionMethod::MetricsBased => metrics_based::attribute_request(request)?,
    };
    attribution.meta.rounding = RoundingContext::from(request.config);
    attribution.compute_residual()?;
    if request.strict_validation && attribution.result_invalid {
        return Err(finstack_quant_core::Error::Validation(format!(
            "strict validation: the {method} attribution of '{}' is invalid: {}",
            request.instrument.id(),
            attribution.meta.notes.join("; ")
        )));
    }
    for (label, tolerance) in [
        ("tolerance_abs", request.tolerance_abs),
        ("tolerance_pct", request.tolerance_pct),
    ] {
        if let Some(value) = tolerance
            && !(value.is_finite() && value >= 0.0)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{label} must be finite and non-negative, got {value}"
            )));
        }
    }
    if let Some(tolerance) = request.tolerance_pct {
        attribution.meta.tolerance_pct = tolerance;
    }

    if let Some(model) = request.credit_factor_model {
        // Repricing methods fill the detail inside their cascade; the linear
        // methods back-solve it here. Additive: `credit_curves_pnl` is unchanged.
        if matches!(
            method,
            AttributionMethod::MetricsBased | AttributionMethod::Taylor(_)
        ) {
            let mut notes = Vec::new();
            match credit_decomposition::credit_factor_detail(
                request,
                model,
                &attribution,
                &mut notes,
            ) {
                Ok(Some(detail)) => {
                    attribution.credit_factor_detail = Some(detail);
                    attribution.meta.num_repricings += 2;
                }
                Ok(None) => {}
                Err(e) => notes.push(format!("credit_factor_detail computation failed: {e}")),
            }
            attribution.meta.notes.extend(notes);
        }
        if let Err(e) =
            credit_decomposition::carry_credit_decomposition(request, model, &mut attribution)
        {
            attribution.meta.notes.push(format!(
                "credit_carry_decomposition computation failed: {e}"
            ));
        }
    }

    if let Some(target_currency) = request
        .target_currency
        .filter(|target| *target != attribution.total_pnl.currency())
    {
        // Every method stamps the opening value unless its two endpoints are
        // priced in different currencies, which a single translation cannot
        // reconcile.
        let val_t0 = attribution.pv_t0.ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "target-currency translation of '{}' needs one native currency, but its \
                 endpoints are priced in different currencies",
                request.instrument.id()
            ))
        })?;
        translate_to_target_currency(
            &mut attribution,
            val_t0,
            target_currency,
            request.market_t0,
            request.market_t1,
            request.as_of_t0,
            request.as_of_t1,
        )?;
    }
    // The caller's absolute tolerance is in the reporting currency, so it is
    // stamped after any translation.
    if let Some(tolerance) = request.tolerance_abs {
        attribution.meta.tolerance_abs = tolerance;
    }
    Ok(attribution)
}

/// Minimal, no-frills P&L bridge: `value(T₁) − value(T₀)`.
///
/// This is the **cheapest** attribution entry point — it prices the
/// instrument once at each date in each market state and returns the
/// scalar total P&L in `target_currency`. FX conversion uses `market_t0` for
/// the T₀ value and `market_t1` for the T₁ value. Use it when you just
/// need the headline number and don't care which
/// factors contributed. For a factor-level decomposition, reach for
/// [`attribute_pnl`] or [`attribute_pnl_metrics_based`](crate::attribute_pnl_metrics_based).
///
/// This is intentionally a thin wrapper over direct repricing plus
/// date-matched FX conversion: the function is cheap, it allocates no scratch
/// buffers, and it contains no factor iteration. Benchmark the heavier
/// methodologies against this baseline to quantify the cost of factor
/// attribution.
///
/// # Arguments
///
/// * `instrument` - Instrument to reprice at both valuation dates.
/// * `market_t0` - Opening market state used to calculate the T₀ value and
///   opening FX conversion.
/// * `market_t1` - Closing market state used to calculate the T₁ value and
///   closing FX conversion.
/// * `as_of_t0` - Opening valuation date used for the T₀ repricing.
/// * `as_of_t1` - Closing valuation date used for the T₁ repricing.
/// * `target_currency` - Currency to report P&L in; FX is resolved from the
///   date-specific market contexts.
///
/// # Returns
///
/// The total P&L `v_t1 − v_t0` in `target_currency`.
///
/// # Errors
///
/// Returns an error if either repricing call fails or if the FX
/// conversion cannot be resolved from the provided market contexts.
///
/// # Examples
///
/// ```
/// use finstack_quant_valuations::instruments::{Instrument, fixed_income::bond::Bond};
/// use finstack_quant_core::{currency::Currency, dates::DayCount,
///     market_data::{context::MarketContext, term_structures::DiscountCurve},
///     math::Compounding, money::Money};
/// use std::sync::Arc;
/// use time::macros::date;
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let start = date!(2025-01-15);
/// let end = date!(2025-01-16);
/// let instrument: Arc<dyn Instrument> = Arc::new(Bond::zero_coupon(
///     "USD-ZERO", Money::from((1_000_000_i64, Currency::USD)), date!(2024-01-15),
///     date!(2026-01-16), Compounding::Continuous, "USD-OIS",
/// )?);
/// let opening = MarketContext::new()
///     .insert(DiscountCurve::flat("USD-OIS", start, 0.0, DayCount::Act365F)?)?;
/// let closing = MarketContext::new().insert(DiscountCurve::builder("USD-OIS")
///     .base_date(end).day_count(DayCount::Act365F)
///     .knots([(0.0, 1.0), (1.0, 0.98)])
///     .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
///     .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend).build()?)?;
/// let pnl = finstack_quant_attribution::pnl_bridge(
///     &instrument, &opening, &closing, start, end, Currency::USD,
/// )?;
/// assert!((pnl.amount() + 20_000.0).abs() < 1e-6);
/// # Ok(())
/// # }
/// ```
pub fn pnl_bridge(
    instrument: &Arc<dyn Instrument>,
    market_t0: &MarketContext,
    market_t1: &MarketContext,
    as_of_t0: Date,
    as_of_t1: Date,
    target_currency: Currency,
) -> finstack_quant_core::Result<Money> {
    let v_t0 = pnl_support::recorded_instrument(instrument, as_of_t0).value(market_t0, as_of_t0)?;
    let v_t1 = pnl_support::recorded_instrument(instrument, as_of_t1).value(market_t1, as_of_t1)?;
    pnl_support::compute_pnl_with_fx(
        v_t0,
        v_t1,
        target_currency,
        market_t0,
        market_t1,
        as_of_t0,
        as_of_t1,
    )
}
