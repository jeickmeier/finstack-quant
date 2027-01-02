//! Metrics-based P&L attribution orchestrator.

use super::context::MetricsContext;
use crate::factors::MarketRestoreFlags;
use crate::pnl_support::*;
use crate::{AttributionFactor, AttributionMethod, MoveUnit, PnlAttribution};
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::{Instrument, MarketDependencies, PricingOptions};
use finstack_quant_valuations::metrics::{MetricId, collect_period_cash};
use finstack_quant_valuations::results::ValuationResult;
use std::borrow::Cow;
use std::sync::Arc;

/// Perform metrics-based P&L attribution for an instrument.
///
/// Uses linear approximation with pre-computed risk metrics. Fast but less
/// accurate than full repricing for large market moves.
///
/// # Bucketed DV01 Support
///
/// Prefers bucketed DV01 (per-curve sensitivities) over aggregate DV01 for
/// rates attribution:
///
/// - **If BucketedDv01 is available**: Computes PnL = Σ(DV01_i × Δr_i) per curve,
///   eliminating basis risk approximation errors.
/// - **Fallback**: Uses aggregate DV01 × avg(Δr_i) with a warning note.
///
/// To get the most accurate rates attribution, include `MetricId::BucketedDv01`
/// in your metrics request when computing valuations.
///
/// # Arguments
///
/// * `instrument` - Instrument to attribute
/// * `market_t0` - Market context at T₀ (for measuring market shifts)
/// * `market_t1` - Market context at T₁ (for measuring market shifts)
/// * `val_t0` - Valuation result at T₀ (with metrics, ideally including BucketedDv01)
/// * `val_t1` - Valuation result at T₁ (with metrics)
/// * `as_of_t0` - Valuation date at T₀
/// * `as_of_t1` - Valuation date at T₁
///
/// # Returns
///
/// P&L attribution using linear approximation with per-curve bucketed metrics.
///
/// # Errors
///
/// Returns error if:
/// - Required metrics are missing
/// - Currency conversion fails
/// - Supplied carry metrics have a `theta_period_days` horizon different
///   from the attribution window. An absent horizon stamp is accepted only
///   for the default one-day window; recompute metrics for longer windows.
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
/// use finstack_quant_valuations::{metrics::MetricId, instruments::PricingOptions};
/// let before = instrument.price_with_metrics(&opening, start, &[MetricId::Dv01], PricingOptions::default())?;
/// let after = instrument.price_with_metrics(&closing, end, &[], PricingOptions::default())?;
/// let pnl = finstack_quant_attribution::attribute_pnl_metrics_based(
///     &instrument, &opening, &closing, &before, &after, start, end,
/// )?;
/// assert!((pnl.total_pnl.amount() + 20_000.0).abs() < 1e-6);
/// # Ok(())
/// # }
/// ```
pub fn attribute_pnl_metrics_based(
    instrument: &Arc<dyn Instrument>,
    market_t0: &MarketContext,
    market_t1: &MarketContext,
    val_t0: &ValuationResult,
    val_t1: &ValuationResult,
    as_of_t0: Date,
    as_of_t1: Date,
) -> Result<PnlAttribution> {
    attribute_measures(
        instrument,
        (market_t0, market_t1),
        (val_t0, val_t1),
        (as_of_t0, as_of_t1),
        None,
    )
}

/// [`attribute_pnl_metrics_based`] for an instrument stated at the opening
/// date, on a recorded or a `simulated` closing market.
fn attribute_measures(
    instrument: &Arc<dyn Instrument>,
    (market_t0, market_t1): (&MarketContext, &MarketContext),
    (val_t0, val_t1): (&ValuationResult, &ValuationResult),
    (as_of_t0, as_of_t1): (Date, Date),
    scenario: Option<&crate::AttributionRequest<'_>>,
) -> Result<PnlAttribution> {
    validate_attribution_period(as_of_t0, as_of_t1)?;

    let total_pnl = compute_pnl_with_fx(
        val_t0.value,
        val_t1.value,
        val_t1.value.currency(),
        market_t0,
        market_t1,
        as_of_t0,
        as_of_t1,
    )?;

    let mut attribution = PnlAttribution::new(
        total_pnl,
        instrument.id(),
        as_of_t0,
        as_of_t1,
        AttributionMethod::MetricsBased,
    );

    stamp_endpoints(&mut attribution, val_t0.value, val_t1.value);

    // Track whether any non-finite factor P&L was encountered. Invalidating
    // the result prevents residual tolerance from reporting a clean result.
    let mut non_finite_detected = false;

    // The headline includes the cash eligible between the two settlement
    // cuts. A simulated request uses its precomputed period cash.
    let projected_period_cash = match scenario {
        Some(request) => request.settlement.ok_or_else(|| {
            finstack_quant_core::Error::Validation("missing simulated period cash".into())
        })?,
        None => collect_period_cash(
            recorded_instrument(instrument, as_of_t0).as_ref(),
            market_t0,
            as_of_t0,
            as_of_t1,
            val_t1.value.currency(),
        )?,
    }
    .total;

    let inputs = MetricsContext::new(
        instrument,
        market_t0,
        market_t1,
        val_t0,
        val_t1,
        (as_of_t0, as_of_t1),
        scenario.and_then(|request| request.pre_shock),
    )?;
    if let Some(error) = &inputs.shifts.vol_shift_error
        && inputs.val_t0.get_measures().keys().any(|id| {
            matches!(
                id.as_str(),
                "vega"
                    | "volga"
                    | "cross_gamma_rates_vol"
                    | "cross_gamma_spot_vol"
                    | "cross_gamma_credit_vol"
                    | "cross_gamma_fx_vol"
            )
        })
    {
        attribution
            .meta
            .notes
            .push(format!("Volatility attribution failed: {error}"));
        non_finite_detected = true;
    }
    let window = match scenario {
        Some(request) => {
            HorizonWindow::for_request(request, instrument.as_ref(), &inputs.market_deps)
        }
        None => HorizonWindow::new(
            instrument.as_ref(),
            &inputs.market_deps,
            (market_t0, market_t1),
            (as_of_t0, as_of_t1),
            false,
        ),
    };
    let mut carry_reprices = 0;
    if scenario.is_some() {
        // Generic Theta can use a different volatility clock or expiry cap.
        // Measure unpartitioned gross carry against the admitted held market
        // and the same period cash as the headline.
        let change = if as_of_t1 > as_of_t0 {
            let held = window.frozen_market(instrument.as_ref())?;
            let mark = window.value(instrument.as_ref(), &held, MarketRestoreFlags::all())?;
            carry_reprices = 1;
            mark.checked_sub(val_t0.value)?
        } else {
            Money::zero(val_t0.value.currency())
        };
        apply_simulated_carry(&mut attribution, change, projected_period_cash)?;
    } else {
        attribution.total_pnl = attribution.total_pnl.checked_add(projected_period_cash)?;
        super::carry::apply(
            &inputs,
            &mut attribution,
            projected_period_cash,
            &mut non_finite_detected,
        )?;
    }
    super::rates::apply(&inputs, &mut attribution, &mut non_finite_detected);
    super::credit::apply(&inputs, &mut attribution, &mut non_finite_detected);
    super::fx::apply(&inputs, &mut attribution, &mut non_finite_detected);
    super::volatility::apply(&inputs, &mut attribution, &mut non_finite_detected);
    super::equity::apply_spot(&inputs, &mut attribution, &mut non_finite_detected);
    super::cross_factor::apply(&inputs, &mut attribution, &mut non_finite_detected)?;
    super::inflation::apply(&inputs, &mut attribution, &mut non_finite_detected);
    super::unmeasured::apply(&inputs, &mut attribution, &mut non_finite_detected)?;

    if non_finite_detected {
        attribution.result_invalid = true;
    }

    // After every factor: cash the window paid beyond its opening projection. A
    // rate fixing has no sensitivity, so it adds to rates. Any other observed
    // level moved with a quote that delta or inflation risk already measures.
    book_realized_period_cash(
        &mut attribution,
        instrument.as_ref(),
        &window,
        projected_period_cash,
        |factor| *factor == AttributionFactor::RatesCurves,
    )?;

    finalize_attribution(
        &mut attribution,
        instrument.id(),
        "metrics_based",
        carry_reprices,
        10.0,
        1.0,
    );

    Ok(attribution)
}

/// Run the metrics-based method on a repricing request.
///
/// Prices the T₀-parameter instrument at T₀ with `metrics` and the instrument
/// at T₁. Recorded windows request matching theta. A simulated window
/// reprices the held market with its own roll elections and period cash. Attribute
/// with [`attribute_pnl_metrics_based`]. `None` requests the default menu
/// narrowed to what the instrument type supports: that menu is a superset, not
/// a request. Prepared endpoints on the request are not used, because the
/// method needs priced measures; prepared measures replace both pricings.
///
/// Quote-space credit metrics ([`QUOTE_SPACE_CREDIT_METRICS`]) replay a hazard
/// curve's calibration recipe. When one of the instrument's hazard curves has
/// no recipe (it was built directly from hazard rates), the default menu is
/// priced without those metrics and a note names the curves; credit-curve P&L
/// then flows to the residual. Volatility metrics are left out of the default
/// menu when a declared volatility is a SABR cube, an FX delta surface or a
/// volatility-index curve, which have no parallel move to pair them with; if
/// that source moved, the result is flagged invalid and a note names it. An
/// explicit `metrics` list is never narrowed.
pub(crate) fn attribute_request(request: &crate::AttributionRequest<'_>) -> Result<PnlAttribution> {
    let crate::AttributionRequest {
        instrument,
        market_t0,
        market_t1,
        as_of_t0,
        as_of_t1,
        model_params_t0,
        ..
    } = *request;
    let instrument_t0 = instrument_at_t0(instrument, model_params_t0)?;
    let opening_t0 = recorded_instrument(&instrument_t0, as_of_t0);
    let deps = crate::pnl_support::attribution_dependencies(opening_t0.as_ref(), market_t0)?;
    let window = HorizonWindow::for_request(request, instrument.as_ref(), &deps);
    let (val_t0, val_t1, menu_note, repricings) = match request.prepared_measures {
        Some((val_t0, val_t1)) => (Cow::Borrowed(val_t0), Cow::Borrowed(val_t1), None, 0),
        None => {
            let (val_t0, menu_note) = price_measures(request, opening_t0.as_ref(), &deps)?;
            let closing = window.closing_state(instrument.as_ref(), MarketRestoreFlags::empty())?;
            let val_t1 = closing
                .as_deref()
                .unwrap_or(instrument.as_ref())
                .price_with_metrics(market_t1, as_of_t1, &[], pricing_options(request))?;
            (Cow::Owned(val_t0), Cow::Owned(val_t1), menu_note, 2)
        }
    };

    let mut attribution = attribute_measures(
        &instrument_t0,
        (market_t0, market_t1),
        (&val_t0, &val_t1),
        (as_of_t0, as_of_t1),
        request.simulated_closing.then_some(request),
    )?;
    attribution.meta.num_repricings += repricings;
    if let Some(note) = menu_note {
        note_warning(&mut attribution, note, instrument.id(), "credit_curves");
    }
    if model_params_t0.is_some() {
        let closing_value_opening_params = window.value(
            instrument_t0.as_ref(),
            market_t1,
            MarketRestoreFlags::empty(),
        )?;
        attribution.model_params_pnl = val_t1.value.checked_sub(closing_value_opening_params)?;
        let step = sensitivity_step(
            "ModelParameters",
            FactorWorking::Repriced {
                pv: closing_value_opening_params,
            },
            attribution.model_params_pnl,
            None,
            &mut attribution.meta.notes,
        );
        attribution.sensitivity_steps.push(step);
        attribution.meta.num_repricings += 1;
    }
    Ok(attribution)
}

/// The request's pricing options with its configuration attached, so that
/// sensitivity bump sizes (e.g. `rate_bump_bp`) reach the producers.
pub(crate) fn pricing_options(request: &crate::AttributionRequest<'_>) -> PricingOptions {
    request
        .pricing_options
        .cloned()
        .unwrap_or_else(finstack_quant_calibration::recalibration::pricing_options)
        .with_config(request.config)
}

/// Price the T₀ instrument with the request's metrics, or with the default
/// menu narrowed as [`attribute_request`] describes. Returns the note naming
/// credit metrics that menu had to drop.
pub(crate) fn price_measures(
    request: &crate::AttributionRequest<'_>,
    instrument_t0: &dyn Instrument,
    deps: &MarketDependencies,
) -> Result<(ValuationResult, Option<String>)> {
    let market_t0 = request.market_t0;
    let metrics_instrument = if request.simulated_closing && request.metrics.is_none() {
        instrument_t0.clone_box()
    } else {
        with_window_theta(instrument_t0, request.as_of_t0, request.as_of_t1)?
    };
    let mut metrics = match request.metrics {
        Some(metrics) => metrics.to_vec(),
        None if request.simulated_closing
            && request.pricing_options.and_then(|p| p.model).is_none() =>
        {
            let registry = request
                .pricing_options
                .and_then(|p| p.metric_registry.as_deref())
                .unwrap_or_else(|| finstack_quant_valuations::pricer::STANDARD.metrics());
            metrics_instrument.applicable_metrics(&crate::default_attribution_metrics(), registry)
        }
        None => finstack_quant_valuations::pricer::STANDARD
            .metrics()
            .applicable_subset(
                &crate::default_attribution_metrics(),
                metrics_instrument.key(),
            ),
    };

    if request.simulated_closing && request.metrics.is_none() {
        metrics.retain(|metric| *metric != MetricId::Theta);
    }
    let pricing_options = pricing_options(request);
    use finstack_quant_valuations::pricer::{InstrumentType, ModelKey};
    let model = pricing_options
        .model
        .unwrap_or_else(|| metrics_instrument.default_model());
    if request.metrics.is_none()
        && metrics_instrument.key() == InstrumentType::Bond
        && !matches!(model, ModelKey::HazardRate | ModelKey::RatesCredit)
    {
        // A rates-only bond has a parallel Z-spread metric. Only a
        // credit-consuming model exposes hazard-quote buckets.
        metrics.retain(|metric| *metric != MetricId::BucketedCs01);
    }
    if request.metrics.is_none() && deps.curves.credit_curves.is_empty() {
        const CREDIT_CROSS_GAMMA: [MetricId; 3] = [
            MetricId::CrossGammaRatesCredit,
            MetricId::CrossGammaSpotCredit,
            MetricId::CrossGammaCreditVol,
        ];
        metrics.retain(|metric| !CREDIT_CROSS_GAMMA.contains(metric));
    }
    if request.metrics.is_none()
        && deps
            .unique_vol_surface_ids()
            .iter()
            .any(|id| !super::unmeasured::has_vol_quotes(market_t0, id))
    {
        metrics.retain(|metric| !VOLATILITY_METRICS.contains(metric));
    }
    let mut menu_note = None;
    let curves = if request.metrics.is_none() {
        unreplayable_hazard_curves(metrics_instrument.as_ref(), market_t0)?
    } else {
        Vec::new()
    };
    if !curves.is_empty() {
        let dropped: Vec<&str> = metrics
            .iter()
            .filter(|metric| QUOTE_SPACE_CREDIT_METRICS.contains(metric))
            .map(MetricId::as_str)
            .collect();
        if !dropped.is_empty() {
            menu_note = Some(format!(
                "Metrics-based attribution dropped {} from the default metric menu: \
                 hazard curve(s) {} carry no calibration recipe (built directly from hazard \
                 rates), so quote-space credit risk is unavailable; credit-curve P&L \
                 flows to residual. Calibrate the hazard curve, or use parallel or waterfall \
                 attribution, to attribute it.",
                dropped.join(", "),
                curves
                    .iter()
                    .map(|curve| format!("'{curve}'"))
                    .collect::<Vec<_>>()
                    .join(", "),
            ));
            metrics.retain(|metric| !QUOTE_SPACE_CREDIT_METRICS.contains(metric));
        }
    }
    let val_t0 = if request.simulated_closing {
        crate::price_horizon_endpoint(
            metrics_instrument.as_ref(),
            market_t0,
            request.as_of_t0,
            &metrics,
            pricing_options,
        )?
    } else {
        metrics_instrument.price_with_metrics(
            market_t0,
            request.as_of_t0,
            &metrics,
            pricing_options,
        )?
    };
    Ok((val_t0, menu_note))
}

/// Default-menu metrics that replay a hazard curve's calibration recipe
/// (par-spread bumps re-bootstrapped through the recalibration provider).
const QUOTE_SPACE_CREDIT_METRICS: [MetricId; 6] = [
    MetricId::Cs01,
    MetricId::BucketedCs01,
    MetricId::SpreadGamma,
    MetricId::CrossGammaRatesCredit,
    MetricId::CrossGammaSpotCredit,
    MetricId::CrossGammaCreditVol,
];

/// Default-menu metrics that need a parallel volatility move.
const VOLATILITY_METRICS: [MetricId; 6] = [
    MetricId::Vega,
    MetricId::Volga,
    MetricId::CrossGammaRatesVol,
    MetricId::CrossGammaSpotVol,
    MetricId::CrossGammaFxVol,
    MetricId::CrossGammaCreditVol,
];

/// The instrument's credit curves that are hazard curves in `market` without
/// a calibration recipe, in dependency order.
fn unreplayable_hazard_curves(
    instrument: &dyn Instrument,
    market: &MarketContext,
) -> Result<Vec<finstack_quant_core::types::CurveId>> {
    Ok(
        crate::pnl_support::attribution_dependencies(instrument, market)?
            .curves
            .credit_curves
            .into_iter()
            .filter(|curve_id| {
                market
                    .get_hazard(curve_id.as_str())
                    .is_ok_and(|hazard| hazard.hazard_calibration().is_none())
            })
            .collect(),
    )
}

pub(super) fn note_warning(
    attribution: &mut PnlAttribution,
    message: impl Into<String>,
    instrument_id: &str,
    factor: &str,
) {
    let message = message.into();
    tracing::warn!(
        instrument_id = %instrument_id,
        factor,
        detail = %message,
        "Attribution soft warning"
    );
    attribution.meta.notes.push(message);
}

/// Append a second-order-only row: `gamma_pnl` from a convexity/gamma metric
/// applied to `market_move` (in `unit`); the first-order amount is zero.
pub(super) fn push_second_order_step(
    attribution: &mut PnlAttribution,
    factor: &str,
    unit: MoveUnit,
    market_move: f64,
    gamma_pnl: f64,
) {
    let currency = attribution.total_pnl.currency();
    let step = sensitivity_step(
        factor,
        FactorWorking::SecondOrder { unit, market_move },
        Money::from((0_i64, currency)),
        Some(gamma_pnl),
        &mut attribution.meta.notes,
    );
    attribution.sensitivity_steps.push(step);
}

/// Append a first-order row for `factor` whose P&L is `explained_pnl`.
pub(super) fn push_first_order_step(
    attribution: &mut PnlAttribution,
    factor: &str,
    working: FactorWorking,
    explained_pnl: f64,
) {
    let currency = attribution.total_pnl.currency();
    let step = sensitivity_step(
        factor,
        working,
        money_or_zero(explained_pnl, currency),
        None,
        &mut attribution.meta.notes,
    );
    attribution.sensitivity_steps.push(step);
}
