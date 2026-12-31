//! Structured-credit Z-spread and spread risk on projected waterfall cashflows.
//!
//! Every spread adds to the zero rate of each payment in the deal's
//! `quote_compounding`. CS01 is a forward 1 bp widening of that spread.
//! The deal and each standalone note use their own projected cashflows.
//! Their collateral assumptions and funding curve stay fixed throughout.

use crate::structured_credit::StructuredCredit;
use crate::structured_credit::metrics::discounted_flows;
use crate::structured_credit::types::constants::{
    Z_SPREAD_INITIAL_BRACKET, Z_SPREAD_SOLVER_TOLERANCE,
};
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::math::units::BASIS_POINTS_PER_UNIT;
use finstack_quant_core::math::units::ONE_BASIS_POINT;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};
use finstack_quant_valuations_core::pricer::ModelKey;
use std::borrow::Cow;

// Z-spread bounds in decimal (not basis points)
// -500 bp to allow for premium bonds at tight spreads
const Z_SPREAD_MIN: f64 = -0.05;
// 5000 bp (50%) for distressed credits
const Z_SPREAD_MAX: f64 = 0.50;
const RELATIVE_BASE_PV_EPSILON: f64 = 1e-12;

fn quoted_target_value(context: &mut MetricContext) -> Result<(f64, f64)> {
    let deal = crate::structured_credit::metrics::metric_deal(context)?;
    let quotes = &deal.instrument_pricing_overrides.market_quotes;
    if quotes.quoted_clean_price_pct.is_none() && quotes.quoted_dirty_price_currency.is_none() {
        return Err(finstack_quant_core::Error::Validation(
            "structured-credit spread metrics require quoted_clean_price_pct or quoted_dirty_price_currency".into(),
        ));
    }
    let quote = super::super::quote::SettlementQuote::from_context(context)?;
    let target = quote
        .external_target(crate::structured_credit::metrics::metric_deal(context)?)?
        .ok_or_else(|| {
            finstack_quant_core::Error::Validation("missing structured-credit quote target".into())
        })?;
    Ok((target, quote.notional))
}

/// Calculates Z-spread for structured credit.
///
/// Z-spread (zero-volatility spread) is the constant spread added to the
/// discount curve that equates the present value of cashflows to the market price.
///
/// # Market Standard Definition
///
/// Z-spread is the constant additive spread `z` such that:
/// ```text
/// Σ CF_i × (1 + (r_i + z) / m)^(-m × t_i) = Market Price
/// ```
/// `r_i` is the zero rate of payment `i` compounded `m` times a year, the
/// deal's `quote_compounding`.
///
/// # Returns
///
/// Z-spread in decimal units (e.g., 0.0175 = 175 basis points)
///
/// # Market Conventions
///
/// - **CLO (fixed)**: 150-300 bp typical for AAA
/// - **ABS (fixed)**: 50-150 bp typical for AAA
/// - **RMBS (fixed)**: 100-250 bp typical
/// - **CMBS (fixed)**: 75-200 bp typical
///
pub(crate) struct ZSpreadCalculator;

impl MetricCalculator for ZSpreadCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let (target, _) = quoted_target_value(context)?;
        let deal = crate::structured_credit::metrics::metric_deal(context)?;
        let settlement = super::super::quote::settlement_date(deal, context.as_of)?;
        let flows = context.cashflows.as_ref().ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "structured-credit Z-spread requires projected cashflows".into(),
            )
        })?;
        let curve = context
            .curves
            .get_discount(deal.discount_curve_id.as_str())?;
        let spread = calculate_tranche_z_spread(
            flows,
            &curve,
            Money::from_model_value(target, deal.pool.get_currency())?,
            settlement,
            deal.quote_compounding,
        )? * ONE_BASIS_POINT;
        if !(Z_SPREAD_MIN..=Z_SPREAD_MAX).contains(&spread) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "structured-credit z-spread {spread} is outside [{Z_SPREAD_MIN}, {Z_SPREAD_MAX}]"
            )));
        }
        Ok(spread)
    }

    fn dependencies(&self) -> &[MetricId] {
        &[]
    }
}

/// A price quote requires a solved Z-spread. The model already discounts the
/// projected cashflows on the base curve, so its incremental spread is zero.
fn cs01_dependencies(context: &MetricContext) -> &'static [MetricId] {
    if context.pricing_model() != Some(ModelKey::StructuredCreditStochastic)
        && context
            .instrument
            .get_instrument_pricing_overrides()
            .is_some_and(|inputs| inputs.market_quotes.has_price_driver())
    {
        &[MetricId::ZSpread]
    } else {
        &[]
    }
}

fn cs01_anchor(context: &MetricContext) -> Result<f64> {
    if context.pricing_model() == Some(ModelKey::StructuredCreditStochastic) {
        return Err(finstack_quant_core::Error::Validation(
            "structured-credit CS01 requires deterministic discounting cashflows, not a stochastic valuation".into(),
        ));
    }
    if cs01_dependencies(context).is_empty() {
        Ok(0.0)
    } else {
        context.computed_metric(&MetricId::ZSpread)
    }
}

/// Signed change in settlement value for a 1 bp widening of the Z-spread.
/// A long position with positive receipts has negative CS01.
pub(crate) struct Cs01Calculator;

impl MetricCalculator for Cs01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let base_spread = cs01_anchor(context)?;
        let deal = crate::structured_credit::metrics::metric_deal(context)?;
        let settlement = super::super::quote::settlement_date(deal, context.as_of)?;
        let disc = context
            .curves
            .get_discount(deal.discount_curve_id.as_str())?;
        let cs01 = calculate_tranche_cs01(
            context.require_cashflows()?,
            disc.as_ref(),
            base_spread,
            settlement,
            deal.quote_compounding,
        )?;
        let component = MetricId::composite(&MetricId::Cs01, &[context.instrument.id()]);
        context.computed.insert(component, cs01);
        Ok(cs01)
    }

    fn dynamic_dependencies<'a>(&'a self, context: &MetricContext) -> Cow<'a, [MetricId]> {
        Cow::Borrowed(cs01_dependencies(context))
    }
}

/// Calculates structured-credit spread duration from Z-spread CS01.
///
/// Spread duration measures the percentage change in price for a 1 % change
/// in spread, expressed in years; it converts CS01 into a duration-like
/// metric.
///
/// The normalization basis is the external quoted-price target used to solve
/// [`MetricId::ZSpread`], not the model PV in `MetricContext::base_value`.
/// This keeps the CS01 numerator and price denominator on the same
/// quote-reproducing basis.
///
/// # Formula
///
/// ```text
/// Spread Duration = -Z-spread CS01 / (Quoted target PV × 0.0001)
/// ```
///
/// Per the workspace canonical CS01 sign convention (see
/// `metrics::sensitivities::cs01`), CS01 is negative for a long tranche /
/// sell protection position; the leading minus sign therefore keeps spread
/// duration positive (in line with modified duration).
///
/// # Interpretation
///
/// - **CLO AAA (floating)**: 0.3-0.5 years (low spread duration)
/// - **ABS (fixed)**: 2-4 years
/// - **RMBS (fixed)**: 3-7 years (varies with prepayments)
/// - **CMBS (fixed)**: 4-8 years (close to modified duration)
///
/// # Key Insight
///
/// For fixed-rate structures, spread duration ≈ modified duration.
/// For floating-rate (CLO), spread duration >> IR duration.
///
pub(crate) struct SpreadDurationCalculator;

impl MetricCalculator for SpreadDurationCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let cs01 = context.computed_metric(&MetricId::Cs01)?;
        if !cs01.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "structured-credit Z-spread CS01 must be finite; got {cs01}"
            )));
        }

        let (base_npv, notional) = quoted_target_value(context)?;
        let base_pv_floor = RELATIVE_BASE_PV_EPSILON * notional.abs().max(1.0);
        if base_npv.abs() <= base_pv_floor {
            return Err(finstack_quant_core::Error::Validation(format!(
                "structured-credit spread duration is undefined for zero or near-zero \
                 quote-reproducing base PV ({base_npv}); minimum magnitude is {base_pv_floor}"
            )));
        }

        let spread_duration = -cs01 / (base_npv * ONE_BASIS_POINT);
        if !spread_duration.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "structured-credit spread duration result must be finite; got {spread_duration}"
            )));
        }

        Ok(spread_duration)
    }

    fn dependencies(&self) -> &[MetricId] {
        &[MetricId::Cs01]
    }
}

/// Calculate tranche-specific Z-spread in basis points.
///
/// Z-spread (zero-volatility spread) is the constant spread added to the
/// discount curve that equates the present value of cashflows to the market price.
///
/// # Arguments
///
/// * `cashflows` - The dated cashflows for the tranche
/// * `discount_curve` - The discount curve for PV calculation
/// * `target_pv` - The target present value to solve for
/// * `as_of` - The valuation date
/// * `compounding` - Quote compounding of the spread: it adds to each
///   payment's zero rate on this basis (semiannual for US securities, annual
///   for most European ones)
///
/// # Returns
///
/// Z-spread in basis points
///
/// # Errors
///
/// Returns an error when the target is not finite and positive, a payment has
/// another currency, a discount factor is invalid or no spread reprices the
/// target.
pub fn calculate_tranche_z_spread(
    cashflows: &[(Date, Money)],
    discount_curve: &DiscountCurve,
    target_pv: Money,
    as_of: Date,
    compounding: Compounding,
) -> Result<f64> {
    if !target_pv.amount().is_finite() || target_pv.amount() <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "Z-spread requires a finite positive dirty settlement target".into(),
        ));
    }
    if cashflows
        .iter()
        .any(|(date, amount)| *date > as_of && amount.currency() != target_pv.currency())
    {
        return Err(finstack_quant_core::Error::Validation(
            "Z-spread target and cashflows must share one currency".into(),
        ));
    }
    let cached_flows = discounted_flows(cashflows, discount_curve, as_of)?;

    let objective = |z: f64| -> Result<f64> {
        let mut pv = finstack_quant_core::math::summation::NeumaierAccumulator::new();
        for &(t, df, amount) in &cached_flows {
            pv.add(amount * compounding.spread_discount_factor(df, t, z)?)?;
        }
        Ok(pv.get_total()? / target_pv.amount() - 1.0)
    };

    // Solve the relative-price objective with a scale-independent tolerance.
    let solver = BrentSolver::new(Z_SPREAD_SOLVER_TOLERANCE, 100)?;
    let z_spread = solver.solve(objective, 0.0, -0.50, 2.0, Z_SPREAD_INITIAL_BRACKET, 20)?;
    let residual = objective(z_spread)?;
    if !residual.is_finite() || residual.abs() > 1e-6 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "structured-credit Z-spread residual {residual} exceeds acceptance tolerance"
        )));
    }

    // Convert to basis points
    Ok(z_spread * BASIS_POINTS_PER_UNIT)
}

/// Signed change in one cashflow's value when `spread` widens by 1 bp.
fn spread_change(
    (t, df, amount): (f64, f64, f64),
    spread: f64,
    compounding: Compounding,
) -> Result<f64> {
    let base = compounding.spread_discount_factor(df, t, spread)?;
    let wider = compounding.spread_discount_factor(df, t, spread + ONE_BASIS_POINT)?;
    Ok(amount * (wider - base))
}

/// Calculate the signed currency change from widening the
/// Z-spread by 1 bp: `PV(z + 1bp) − PV(z)`. The projected waterfall stays
/// fixed. A long tranche with positive receipts has negative CS01.
///
/// # Arguments
///
/// * `cashflows` - Projected payments in one currency. Payments on or before
///   settlement are excluded.
/// * `discount_curve` - Base discount factors from settlement to payment dates.
/// * `z_spread` - Annual spread as a decimal in `compounding`, zero at model value.
/// * `as_of` - Settlement date from which the spread accrues on Act/365F.
/// * `compounding` - Quote compounding of `z_spread` and of its 1 bp widening.
///
/// # Errors
///
/// Returns an error on invalid discount factors, year fractions or nonfinite amounts.
pub fn calculate_tranche_cs01(
    cashflows: &[(Date, Money)],
    discount_curve: &DiscountCurve,
    z_spread: f64,
    as_of: Date,
    compounding: Compounding,
) -> Result<f64> {
    let mut change = finstack_quant_core::math::summation::NeumaierAccumulator::new();
    for flow in discounted_flows(cashflows, discount_curve, as_of)? {
        change.add(spread_change(flow, z_spread, compounding)?)?;
    }
    change.get_total()
}

/// Spread convexity of a tranche's cashflows at `z_spread` (years²).
///
/// Central second difference of the spread-discounted PV,
/// `(PV(z + 1bp) + PV(z − 1bp) − 2·PV(z)) / (PV(z) · 1bp²)`, with the same
/// quote compounding as the z-spread solver and CS01, so the spread duration
/// and this convexity form one consistent second-order price expansion in the
/// spread.
///
/// # Arguments
///
/// * `cashflows` - The dated cashflows for the tranche
/// * `discount_curve` - The discount curve for PV calculation
/// * `z_spread` - The Z-spread in decimal (not basis points)
/// * `as_of` - The settlement date; flows on or before it are excluded
/// * `compounding` - Quote compounding of the spread and of its shifts
///
/// # Returns
///
/// Spread convexity in years²; `0.0` when the spread-discounted PV is not
/// positive.
///
/// # Errors
///
/// Returns an error if a year fraction or discount factor cannot be computed.
pub(crate) fn calculate_tranche_spread_convexity(
    cashflows: &[(Date, Money)],
    discount_curve: &DiscountCurve,
    z_spread: f64,
    as_of: Date,
    compounding: Compounding,
) -> Result<f64> {
    let mut base = finstack_quant_core::math::summation::NeumaierAccumulator::new();
    let mut up = finstack_quant_core::math::summation::NeumaierAccumulator::new();
    let mut down = finstack_quant_core::math::summation::NeumaierAccumulator::new();
    for (t, df, amount) in discounted_flows(cashflows, discount_curve, as_of)? {
        let value = |spread| -> Result<f64> {
            Ok(amount * compounding.spread_discount_factor(df, t, spread)?)
        };
        base.add(value(z_spread)?)?;
        up.add(value(z_spread + ONE_BASIS_POINT)?)?;
        down.add(value(z_spread - ONE_BASIS_POINT)?)?;
    }
    let pv = base.get_total()?;
    if pv <= 0.0 {
        return Ok(0.0);
    }
    Ok((up.get_total()? + down.get_total()? - 2.0 * pv) / (pv * ONE_BASIS_POINT * ONE_BASIS_POINT))
}

/// Calculate the discount margin (curve DM) for a floating-rate tranche.
///
/// Follows the workspace's canonical FRN discount-margin convention (see the
/// bond `DiscountMarginCalculator`, Fabozzi / Bloomberg YAS): the tranche's
/// contractual cashflows are projected once — floating coupons off the index
/// forward curve at the contractual quoted margin, unchanged by the DM — and
/// the solver then applies a constant additive spread to the DEAL DISCOUNT
/// CURVE until those cashflows reproduce `target_pv`.
///
/// This is a **curve DM**: when the deal's discount curve differs from the
/// tranche's projection index curve, the solved DM includes that basis, so it
/// is not the pure spread-over-index quote a dealer run shows. On a
/// consistent curve setup where the discount curve equals the index curve, a
/// tranche priced at par solves to (approximately) its contractual quoted
/// margin. The margin is in the deal's `quote_compounding`, like the tranche
/// Z-spread.
///
/// The returned decimal is zero when the quoted price equals the model price.
/// A richer (higher) price produces a negative margin; a cheaper (lower)
/// price produces a positive margin.
///
/// # Arguments
///
/// * `deal` - Structured-credit deal owning the tranche and defining its
///   contractual cashflows and discount-curve identifier.
/// * `tranche_id` - Identifier of the floating-rate tranche whose projected
///   cashflows are spread-discounted.
/// * `market` - Market context supplying the discount curve and any forward
///   curves or historical fixings required to project contractual cashflows.
/// * `as_of` - Valuation date used for cashflow projection and discounting.
/// * `market_price_pct` - Clean settlement price as a percent of the
///   tranche's CURRENT balance (`98.5` = 98.5% of current face). Accrued
///   interest is added at the deal's `quote_settlement_date` (valuation date
///   when absent); the buyer owns only flows after that date.
///
/// # Returns
///
/// Curve discount margin in decimal units (`0.0125` = 125 bp).
///
/// # Errors
///
/// Returns an error if the deal fails validation, the tranche is missing or is
/// fixed-rate, the price is not finite and positive, required
/// discount/projection market data is unavailable, or the spread solve fails
/// or exceeds the ±5000 bp bound.
pub fn tranche_discount_margin(
    deal: &StructuredCredit,
    tranche_id: &str,
    market: &MarketContext,
    as_of: Date,
    market_price_pct: f64,
) -> Result<f64> {
    deal.validate_for_pricing()?;
    let tranche = deal.tranches.require(tranche_id)?;

    let RateSpec::Floating(_) = &tranche.coupon else {
        return Err(finstack_quant_core::Error::Validation(format!(
            "DiscountMargin is only defined for floating-rate tranches; '{tranche_id}' is fixed-rate"
        )));
    };

    // Project contractual cashflows once, then solve an additive discount
    // spread through the shared z-spread kernel.
    let cashflows = (deal).tranche_cashflows(tranche_id, market, as_of)?;

    let quote = super::super::quote::SettlementQuote::for_tranche(
        deal,
        as_of,
        tranche.current_balance.amount(),
        &cashflows,
    )?;
    let target_pv = Money::from_model_value(
        quote.clean_target(market_price_pct)?,
        tranche.original_balance.currency(),
    )?;
    let disc_curve_id = deal.discount_curve_id.as_str();
    let discount_curve = market.get_discount(disc_curve_id)?;

    let z_spread_bp = calculate_tranche_z_spread(
        &cashflows.cashflows,
        discount_curve.as_ref(),
        target_pv,
        quote.settlement,
        deal.quote_compounding,
    )?;

    Ok(checked_discount_margin_bp(z_spread_bp)? * ONE_BASIS_POINT)
}

/// Discount margin in basis points from a floater's solved z-spread.
///
/// The discount margin of a floating-rate tranche is the z-spread of its
/// projected flows; this applies the ±5000 bp plausibility bound.
///
/// # Arguments
///
/// * `z_spread_bp` - Solved additive discount spread of the floater's
///   projected cashflows, in basis points.
///
/// # Errors
///
/// Returns `Error::Validation` when the spread is non-finite or its magnitude
/// exceeds 5000 bp.
pub(crate) fn checked_discount_margin_bp(z_spread_bp: f64) -> Result<f64> {
    if !z_spread_bp.is_finite() || z_spread_bp.abs() > 5000.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Discount margin {z_spread_bp} bp exceeds reasonable bounds (±5000 bp)"
        )));
    }
    Ok(z_spread_bp)
}

/// Locate the tenor bucket(s) for year fraction `t`, with a triangular weight.
///
/// Returns `(lo, hi, w_hi)`: `t`'s sensitivity is split `(1 - w_hi)` to
/// `buckets[lo]` and `w_hi` to `buckets[hi]`. At or beyond the grid ends,
/// `lo == hi` and the whole weight lands in one bucket. The two weights always
/// sum to 1, so a per-cashflow split reconciles exactly to the parallel total.
fn locate_bucket(t: f64, buckets: &[f64]) -> (usize, usize, f64) {
    let last = buckets.len() - 1;
    if t <= buckets[0] {
        return (0, 0, 0.0);
    }
    if t >= buckets[last] {
        return (last, last, 0.0);
    }
    for i in 0..last {
        if t < buckets[i + 1] {
            let w = (t - buckets[i]) / (buckets[i + 1] - buckets[i]);
            return (i, i + 1, w);
        }
    }
    (last, last, 0.0)
}

/// Key-rate (bucketed) CS01 calculator for structured credit.
///
/// Mirrors [`Cs01Calculator`] — a 1 bp z-spread shock — but attributes each
/// cashflow's spread sensitivity to standard tenor buckets via triangular
/// (linear) allocation by the cashflow's year fraction. Because each
/// cashflow's two triangular weights sum to 1, the per-bucket CS01s sum
/// **exactly** to the parallel z-spread CS01.
///
/// There is no credit *curve* here — the z-spread is a scalar — so "key-rate"
/// means *where in time* the spread sensitivity sits, not a per-tenor curve
/// bump. The per-tenor series is stored under
/// `bucketed_cs01::{instrument_id}::{tenor}`.
pub struct BucketedCs01Calculator;

impl MetricCalculator for BucketedCs01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        use finstack_quant_valuations_core::metrics::{
            STANDARD_BUCKETS_YEARS, format_bucket_label,
        };

        let base_spread = cs01_anchor(context)?;
        let deal = crate::structured_credit::metrics::metric_deal(context)?;
        let settlement = super::super::quote::settlement_date(deal, context.as_of)?;
        let disc = context
            .curves
            .get_discount(deal.discount_curve_id.as_str())?;
        let cached = discounted_flows(context.require_cashflows()?, &disc, settlement)?;

        // Each cashflow's z-spread CS01 contribution, triangular-allocated to
        // the surrounding standard tenor buckets.
        let buckets = STANDARD_BUCKETS_YEARS;
        let mut bucket_pnl = vec![0.0_f64; buckets.len()];
        for flow in cached {
            let sens = spread_change(flow, base_spread, deal.quote_compounding)?;
            let (lo, hi, w_hi) = locate_bucket(flow.0, &buckets);
            bucket_pnl[lo] += sens * (1.0 - w_hi);
            if hi != lo {
                bucket_pnl[hi] += sens * w_hi;
            }
        }

        let series: Vec<(std::borrow::Cow<'static, str>, f64)> = buckets
            .iter()
            .zip(bucket_pnl.iter())
            .map(|(&t, &pnl)| (format_bucket_label(t), pnl))
            .collect();
        let total: f64 = bucket_pnl.iter().sum();

        context.store_bucketed_series(
            MetricId::composite(&MetricId::BucketedCs01, &[context.instrument.id()]),
            series,
        );
        Ok(total)
    }

    fn dynamic_dependencies<'a>(&'a self, context: &MetricContext) -> Cow<'a, [MetricId]> {
        Cow::Borrowed(cs01_dependencies(context))
    }
}

#[cfg(test)]
mod zspread_quote_tests {
    use super::*;
    use crate::structured_credit::types::DealAccruals;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_valuations_core::instruments::pricing_overrides::MarketQuoteOverrides;
    use std::sync::Arc;
    use time::Month;

    fn context_without_quote() -> MetricContext {
        let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let payment_date = Date::from_calendar_date(2026, Month::January, 1).expect("valid date");
        let deal = StructuredCredit::example().expect("example");
        let discount_curve_id = deal.discount_curve_id.clone();
        let market = MarketContext::new()
            .insert(
                DiscountCurve::builder(discount_curve_id.as_str())
                    .base_date(as_of)
                    .knots([(0.0, 1.0), (1.0, 0.95)])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("valid curve"),
            )
            .expect("insert market curve");
        let mut context = MetricContext::new(
            Arc::new(deal),
            Arc::new(market),
            as_of,
            Money::from((95_i64, Currency::USD)),
            MetricContext::default_config(),
        );
        context.cashflows = Some(vec![(payment_date, Money::from((100_i64, Currency::USD)))]);
        context.discount_curve_id = Some(discount_curve_id);
        context.notional = Some(Money::from((100_i64, Currency::USD)));
        // No principal event settles on or before the valuation date.
        context.tagged_cashflows = Some(Vec::new());
        context.computed.insert(MetricId::DirtyPrice, 95.0);
        context
    }

    fn context_with_quote(quoted_price_pct: f64) -> MetricContext {
        let mut context = context_without_quote();
        let mut deal = crate::structured_credit::metrics::metric_deal(&context)
            .expect("deal")
            .clone();
        deal.instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct = Some(quoted_price_pct);
        let cashflows = context.cashflows.take();
        let discount_curve_id = context.discount_curve_id.take();
        let notional = context.notional.take();
        let tagged_cashflows = context.tagged_cashflows.take();
        let computed = std::mem::take(&mut context.computed);
        context.set_instrument(Arc::new(deal));
        context.cashflows = cashflows;
        context.discount_curve_id = discount_curve_id;
        context.notional = notional;
        context.tagged_cashflows = tagged_cashflows;
        context.computed = computed;
        context.set_ext(DealAccruals(Vec::new()));
        context
    }

    #[test]
    fn registry_quote_dependent_spread_metrics_reject_a_missing_quote() {
        for requested in [MetricId::ZSpread, MetricId::SpreadDuration] {
            let mut context = context_without_quote();
            let err = crate::STRUCTURED_CREDIT
                .metrics()
                .compute(std::slice::from_ref(&requested), &mut context)
                .expect_err("quote-dependent spread metrics must require an external quote");
            let message = err.to_string();
            assert!(
                message.contains("quoted_clean_price_pct"),
                "{requested} must identify the missing quote; got: {message}"
            );
        }
    }

    #[test]
    fn spread_duration_depends_only_on_cs01() {
        assert_eq!(SpreadDurationCalculator.dependencies(), &[MetricId::Cs01]);
    }

    #[test]
    fn cs01_reprices_a_single_receipt_at_model_or_quoted_settlement_value() {
        // Closed-form USD change for a 1 bp quarterly shock to a single
        // one-year receipt valued at 95 model or 90 quoted, evaluated offline
        // as 100 / (1 + (z + s) / 4)^4.
        for (mut context, quoted, expected) in [
            (context_without_quote(), false, -0.009_378_377_489_215_28),
            (context_with_quote(90.0), true, -0.008_765_500_109_459_506),
        ] {
            crate::STRUCTURED_CREDIT
                .metrics()
                .compute(&[MetricId::Cs01, MetricId::BucketedCs01], &mut context)
                .expect("spread risk");
            for metric in [MetricId::Cs01, MetricId::BucketedCs01] {
                assert!((context.computed[&metric] - expected).abs() < 1e-10);
            }
            assert_eq!(context.computed.contains_key(&MetricId::ZSpread), quoted);
        }
    }

    #[test]
    fn cs01_rejects_deterministic_cashflows_seeded_under_stochastic_pricing() {
        use finstack_quant_valuations_core::pricer::PricingDispatch;

        for metric in [MetricId::Cs01, MetricId::BucketedCs01] {
            let mut context = context_without_quote();
            context.set_pricer_dispatch(PricingDispatch::registered(
                ModelKey::StructuredCreditStochastic,
                crate::STRUCTURED_CREDIT.shared_pricers(),
            ));
            let error = crate::STRUCTURED_CREDIT
                .metrics()
                .compute(&[metric], &mut context)
                .expect_err("an MC value must not silently use deterministic sensitivities");
            assert!(error.to_string().contains("stochastic valuation"));
        }
    }

    #[test]
    fn spread_duration_normalizes_by_quote_reproducing_target() {
        let mut context = context_with_quote(90.0);
        crate::STRUCTURED_CREDIT
            .metrics()
            .compute(&[MetricId::SpreadDuration], &mut context)
            .expect("quoted spread duration");

        // One-year receipt, forward 1 bp spread shock normalized by the
        // 90 quote. Using the 95 model PV instead would give 0.922684 years.
        let spread_duration = context.computed[&MetricId::SpreadDuration];
        let expected = 0.973_944_456_606_611_7;

        assert!(
            (spread_duration - expected).abs() < 1e-12,
            "spread duration must normalize by the quoted target: \
             metric={spread_duration}, expected={expected}"
        );
    }

    #[test]
    fn spread_duration_rejects_zero_near_zero_and_nonfinite_quote_targets() {
        for quoted_price_pct in [0.0, 1e-13, f64::NAN, f64::INFINITY] {
            let mut context = context_with_quote(quoted_price_pct);
            context.computed.insert(MetricId::Cs01, -0.01);

            let err = SpreadDurationCalculator
                .calculate(&mut context)
                .expect_err("invalid quote target must fail closed");
            let message = err.to_string();
            assert!(
                message.contains("quote") || message.contains("base PV"),
                "error must identify the invalid normalization basis; got: {message}"
            );
        }
    }

    #[test]
    fn spread_duration_rejects_nonfinite_cs01_and_result() {
        for cs01 in [f64::NAN, f64::INFINITY] {
            let mut context = context_with_quote(95.0);
            context.computed.insert(MetricId::Cs01, cs01);

            let err = SpreadDurationCalculator
                .calculate(&mut context)
                .expect_err("non-finite CS01 must fail closed");
            assert!(
                err.to_string().contains("CS01"),
                "error must identify non-finite CS01; got: {err}"
            );
        }
    }

    /// An external quote breaks the model-price spread circularity.
    #[test]
    fn quoted_price_override_has_one_market_quote_owner() {
        let mut overrides = MarketQuoteOverrides::default();
        assert!(
            overrides.quoted_clean_price_pct.is_none(),
            "no quote by default, so existing behaviour is unchanged"
        );

        overrides.quoted_clean_price_pct = Some(98.5);
        assert_eq!(
            overrides.quoted_clean_price_pct,
            Some(98.5),
            "a quoted price must survive on MarketQuoteOverrides so ZSpread \
             has a target that did not come from the model"
        );
    }

    /// The external quote round-trips through JSON binding inputs.
    #[test]
    fn quoted_price_override_round_trips_through_json() {
        let overrides = MarketQuoteOverrides {
            quoted_clean_price_pct: Some(102.25),
            ..Default::default()
        };

        let json = serde_json::to_string(&overrides).expect("serialize");
        assert!(
            json.contains("quoted_clean_price_pct"),
            "a set quote must serialize; got {json}"
        );

        let parsed: MarketQuoteOverrides = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(parsed.quoted_clean_price_pct, Some(102.25));

        // And an absent quote must not bloat the wire format.
        let empty = MarketQuoteOverrides::default();
        let empty_json = serde_json::to_string(&empty).expect("serialize");
        assert!(
            !empty_json.contains("quoted_clean_price_pct"),
            "an unset quote must be skipped on the wire; got {empty_json}"
        );
    }
}
