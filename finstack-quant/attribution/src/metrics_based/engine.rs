//! Metrics-based P&L attribution orchestrator.

use super::context::MetricsContext;
use crate::pnl_support::*;
use crate::{AttributionMethod, MoveUnit, PnlAttribution};
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::metrics::{MetricId, collect_period_cash};
use finstack_quant_valuations::results::ValuationResult;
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
/// ```no_run
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_core::market_data::context::MarketContext;
/// use finstack_quant_core::money::Money;
/// use finstack_quant_attribution::attribute_pnl_metrics_based;
/// use finstack_quant_valuations::instruments::Instrument;
/// use finstack_quant_valuations::instruments::rates::deposit::Deposit;
/// use finstack_quant_valuations::instruments::PricingOptions;
/// use finstack_quant_valuations::metrics::MetricId;
/// use std::sync::Arc;
/// use time::macros::date;
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let as_of_t0 = date!(2025-01-15);
/// let as_of_t1 = date!(2025-01-16);
/// let market_t0 = MarketContext::new();
/// let market_t1 = MarketContext::new();
///
/// // Minimal instrument (for compilation); real attribution requires populated market context.
/// let instrument = Arc::new(
///     Deposit::builder()
///         .id("DEP-1D".into())
///         .notional(Money::from((1_000_000_i64, Currency::USD)))
///         .start_date(as_of_t0)
///         .maturity(as_of_t1)
///         .day_count(finstack_quant_core::dates::DayCount::Act360)
///         .discount_curve_id("USD-OIS".into())
///         .build()
///         .expect("deposit builder should succeed"),
/// ) as Arc<dyn Instrument>;
///
/// // Compute valuations with bucketed metrics for best accuracy
/// let metrics = vec![
///     MetricId::Theta,
///     MetricId::Dv01,
///     MetricId::BucketedDv01,
///     MetricId::Cs01,
///     MetricId::Vega
/// ];
/// let val_t0 = instrument.price_with_metrics(&market_t0, as_of_t0, &metrics, PricingOptions::default())?;
/// let val_t1 = instrument.price_with_metrics(&market_t1, as_of_t1, &metrics, PricingOptions::default())?;
///
/// let attribution = attribute_pnl_metrics_based(
///     &instrument,
///     &market_t0,
///     &market_t1,
///     &val_t0,
///     &val_t1,
///     as_of_t0,
///     as_of_t1,
/// )?;
/// # let _ = attribution;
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

    // Total-return basis : `PnlAttribution::new` captured the
    // raw MTM (`val_t1 − val_t0`) in `mark_to_market_pnl`; add cashflows paid
    // inside [T₀, T₁) so `total_pnl` matches the total-return convention the
    // carry metrics use (Theta / CarryTotal include period cashflows — see
    // `valuations::metrics::sensitivities::theta`). Without this, a coupon
    // payment date produced `residual ≈ −coupon` and a spurious tolerance
    // breach. Mirrors `apply_total_return_carry` on the reprice-based paths;
    // carry itself is NOT adjusted here because the metrics already carry the
    // cashflow component.
    let projected_period_cash = collect_period_cash(
        instrument.as_ref(),
        market_t0,
        as_of_t0,
        as_of_t1,
        val_t1.value.currency(),
    )?
    .total;
    attribution.total_pnl = attribution.total_pnl.checked_add(projected_period_cash)?;

    let inputs = MetricsContext::new(
        instrument, market_t0, market_t1, val_t0, val_t1, as_of_t0, as_of_t1,
    )?;
    if let Some(error) = &inputs.shifts.vol_shift_error
        && inputs.val_t0.measures.keys().any(|id| {
            matches!(
                id.as_str(),
                "vega"
                    | "volga"
                    | "cross_gamma_spot_vol"
                    | "cross_gamma_rates_vol"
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
    super::carry::apply(
        &inputs,
        &mut attribution,
        projected_period_cash,
        &mut non_finite_detected,
    )?;
    super::rates::apply(&inputs, &mut attribution, &mut non_finite_detected);
    super::credit::apply(&inputs, &mut attribution, &mut non_finite_detected);
    super::fx::apply(&inputs, &mut attribution, &mut non_finite_detected);
    super::volatility::apply(&inputs, &mut attribution, &mut non_finite_detected);
    super::equity::apply_spot(&inputs, &mut attribution, &mut non_finite_detected);
    super::cross_factor::apply(&inputs, &mut attribution, &mut non_finite_detected);
    super::inflation::apply(&inputs, &mut attribution, &mut non_finite_detected);

    if non_finite_detected {
        attribution.result_invalid = true;
    }

    // After every factor: a coupon reset inside the window pays at its
    // realized fixing, and the difference from the projection adds to rates.
    crate::pnl_support::book_realized_period_cash(
        &mut attribution,
        instrument.as_ref(),
        (market_t0, market_t1),
        (as_of_t0, as_of_t1),
        projected_period_cash,
    )?;

    finalize_attribution(
        &mut attribution,
        instrument.id(),
        "metrics_based",
        0,
        10.0,
        1.0,
    );

    Ok(attribution)
}

/// Run the metrics-based method on a repricing request.
///
/// Prices the T₀-parameter instrument at T₀ with `metrics` (its theta horizon
/// set to the attribution window) and the instrument at T₁, then attributes
/// with [`attribute_pnl_metrics_based`]. `None` requests the default menu
/// narrowed to what the instrument type supports: that menu is a superset, not
/// a request. Prepared endpoints on the request are not used, because the
/// method needs priced measures.
///
/// Quote-space credit metrics ([`QUOTE_SPACE_CREDIT_METRICS`]) replay a hazard
/// curve's calibration recipe. When one of the instrument's hazard curves has
/// no recipe (it was built directly from hazard rates), the default menu is
/// priced without those metrics and a note names the curves; credit-curve P&L
/// then flows to the residual. An explicit `metrics` list is never narrowed.
pub(crate) fn attribute_request(request: &crate::AttributionRequest<'_>) -> Result<PnlAttribution> {
    let crate::AttributionRequest {
        instrument,
        market_t0,
        market_t1,
        as_of_t0,
        as_of_t1,
        config,
        model_params_t0,
        ..
    } = *request;
    let instrument_t0 = instrument_at_t0(instrument, model_params_t0)?;
    let mut metrics_instrument = instrument_t0.clone_box();
    // A zero-day window has no carry (the metrics-based carry step zeroes it),
    // so the theta horizon is only set for a real window.
    let window_days = (as_of_t1 - as_of_t0).whole_days();
    if window_days > 0
        && let Some(overrides) = metrics_instrument.get_metric_pricing_overrides_mut()
    {
        let days = u32::try_from(window_days).map_err(|_| {
            finstack_quant_core::Error::Validation(format!(
                "attribution window of {window_days} days exceeds the theta horizon range"
            ))
        })?;
        overrides.theta_period = Some(finstack_quant_core::dates::Tenor::new(
            days,
            finstack_quant_core::dates::TenorUnit::Days,
        )?);
    }
    let metrics_instrument: Arc<dyn Instrument> = Arc::from(metrics_instrument);
    let mut metrics = match request.metrics {
        Some(metrics) => metrics.to_vec(),
        None => finstack_quant_valuations::pricer::STANDARD
            .metrics()
            .applicable_subset(
                &crate::default_attribution_metrics(),
                metrics_instrument.key(),
            ),
    };

    // Attach FinstackConfig so sensitivity bump knobs (e.g. rate_bump_bp)
    // reach the producer instead of silently falling back to defaults.
    let pricing_options = request
        .pricing_options
        .cloned()
        .unwrap_or_else(finstack_quant_calibration::recalibration::pricing_options)
        .with_config(config);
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
    let val_t0 = metrics_instrument.price_with_metrics(
        market_t0,
        as_of_t0,
        &metrics,
        pricing_options.clone(),
    )?;
    let val_t1 = instrument.price_with_metrics(market_t1, as_of_t1, &[], pricing_options)?;

    let mut attribution = attribute_pnl_metrics_based(
        &metrics_instrument,
        market_t0,
        market_t1,
        &val_t0,
        &val_t1,
        as_of_t0,
        as_of_t1,
    )?;
    attribution.meta.num_repricings = 2;
    if let Some(note) = menu_note {
        note_warning(&mut attribution, note, instrument.id(), "credit_curves");
    }
    if model_params_t0.is_some() {
        let closing_value_opening_params = instrument_t0.value(market_t1, as_of_t1)?;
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
        Some(money_or_zero(gamma_pnl, currency)),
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
