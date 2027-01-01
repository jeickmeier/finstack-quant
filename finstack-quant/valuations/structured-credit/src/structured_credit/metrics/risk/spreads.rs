//! Structured-credit Z-spread and spread risk on projected waterfall cashflows.
//!
//! Every spread adds to the zero rate of each payment in the deal's
//! `quote_compounding`. CS01 is a forward 1 bp widening of that spread.
//! The deal and each standalone note use their own projected cashflows.
//! Their collateral assumptions and funding curve stay fixed throughout.

use crate::structured_credit::StructuredCredit;
use crate::structured_credit::metrics::discounted_flows;
use crate::structured_credit::types::constants::Z_SPREAD_SOLVER_TOLERANCE;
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
        let quote = super::super::quote::SettlementQuote::from_context(context)?;
        let deal = crate::structured_credit::metrics::metric_deal(context)?;
        let flows = quote.entitled_flows(
            deal,
            context.cashflows.as_ref().ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "structured-credit Z-spread requires projected cashflows".into(),
                )
            })?,
        );
        let curve = context
            .curves
            .get_discount(deal.discount_curve_id.as_str())?;
        let spread = calculate_tranche_z_spread(
            &flows,
            &curve,
            Money::from_model_value(target, deal.pool.get_currency())?,
            quote.settlement,
            deal.quote_compounding,
        )? * ONE_BASIS_POINT;
        if !spread.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "structured-credit z-spread must be finite, got {spread}"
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
        let deal = crate::structured_credit::metrics::metric_deal(context)?;
        if deal.zero_z_spread_cs01 {
            Ok(0.0)
        } else {
            Err(finstack_quant_core::Error::Validation(
                "structured-credit CS01 requires an external price quote \
                 (quoted_clean_price_pct or quoted_dirty_price_currency) or explicit \
                 zero_z_spread_cs01 opt-in (Record 21 item 3)"
                    .into(),
            ))
        }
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
        let quote = super::super::quote::SettlementQuote::from_context(context)?;
        let deal = crate::structured_credit::metrics::metric_deal(context)?;
        let disc = context
            .curves
            .get_discount(deal.discount_curve_id.as_str())?;
        let entitled = quote.entitled_flows(deal, context.require_cashflows()?);
        let cs01 = calculate_tranche_cs01(
            &entitled,
            disc.as_ref(),
            base_spread,
            quote.settlement,
            deal.quote_compounding,
        )?;
        let component = MetricId::composite(&MetricId::Cs01, &[context.instrument.id()]);
        context.insert_computed(component, cs01)?;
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

/// Explicit finite Z-spread bracket `[-0.95, 10.0]` (annual decimal) used by
/// [`calculate_tranche_z_spread`]; no hidden bracket widening is performed.
const Z_SPREAD_BRACKET_LOW: f64 = -0.95;
const Z_SPREAD_BRACKET_HIGH: f64 = 10.0;

/// Calculate tranche-specific Z-spread in basis points using checked Brent on
/// an explicit finite bracket (no hidden bracket widening) with native
/// discount-curve elapsed time and unit multiplier on entitled same-day
/// settlement cash.
///
/// # Arguments
///
/// * `cashflows` - Entitled dated cashflows for the tranche (`date >= as_of`).
/// * `discount_curve` - The discount curve for PV calculation and native elapsed time `τ`.
/// * `target_pv` - Positive dirty settlement target present value to solve for.
/// * `as_of` - The settlement date.
/// * `compounding` - Quote compounding of the spread.
///
/// # Returns
///
/// Z-spread in basis points.
///
/// # Errors
///
/// Returns an error when the target is not finite and positive, is at or below
/// immediate settlement cash, a payment has another currency, any exposed
/// cashflow is negative, no positive exposed cashflow exists, a discount factor
/// is invalid, or no spread in the explicit bracket reproduces the target within
/// the native-currency residual gate.
pub fn calculate_tranche_z_spread(
    cashflows: &[(Date, Money)],
    discount_curve: &DiscountCurve,
    target_pv: Money,
    as_of: Date,
    compounding: Compounding,
) -> Result<f64> {
    calculate_tranche_z_spread_in_bracket(
        cashflows,
        discount_curve,
        target_pv,
        as_of,
        compounding,
        Z_SPREAD_BRACKET_LOW,
        Z_SPREAD_BRACKET_HIGH,
    )
}

/// Calculate tranche-specific Z-spread in basis points on an explicit finite
/// annual decimal bracket `[bracket_low, bracket_high]` with no hidden widening.
///
/// # Arguments
///
/// * `cashflows` - Entitled dated cashflows for the tranche (`date >= as_of`).
/// * `discount_curve` - Discount curve for PV calculation and native elapsed time `τ`.
/// * `target_pv` - Positive dirty settlement target present value.
/// * `as_of` - Settlement date; same-day cash carries unit spread multiplier.
/// * `compounding` - Quote compounding of the spread.
/// * `bracket_low` - Finite lower annual decimal spread bound.
/// * `bracket_high` - Finite upper annual decimal spread bound (`> bracket_low`).
///
/// # Errors
///
/// Returns an error on invalid bracket, currency mismatch, non-positive target
/// above immediate cash, negative exposed flows, missing positive exposure, or
/// residual gate failure.
pub fn calculate_tranche_z_spread_in_bracket(
    cashflows: &[(Date, Money)],
    discount_curve: &DiscountCurve,
    target_pv: Money,
    as_of: Date,
    compounding: Compounding,
    bracket_low: f64,
    bracket_high: f64,
) -> Result<f64> {
    if !bracket_low.is_finite() || !bracket_high.is_finite() || bracket_low >= bracket_high {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Z-spread bracket [{bracket_low}, {bracket_high}] must be finite with low < high"
        )));
    }
    if !target_pv.amount().is_finite() || target_pv.amount() <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "Z-spread requires a finite positive dirty settlement target".into(),
        ));
    }
    if cashflows
        .iter()
        .any(|(date, amount)| *date >= as_of && amount.currency() != target_pv.currency())
    {
        return Err(finstack_quant_core::Error::Validation(
            "Z-spread target and cashflows must share one currency".into(),
        ));
    }
    let cached_flows = discounted_flows(cashflows, discount_curve, as_of)?;
    let mut immediate_cash = 0.0_f64;
    let mut has_positive_exposed = false;
    for &(t, df, amt) in &cached_flows {
        if !amt.is_finite() || !df.is_finite() || df <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "Z-spread requires finite cashflows and positive discount factors".into(),
            ));
        }
        if t <= 0.0 {
            immediate_cash += amt;
        } else {
            if amt < 0.0 {
                return Err(finstack_quant_core::Error::Validation(
                    "Z-spread requires nonnegative future exposed cashflows".into(),
                ));
            }
            if amt > 0.0 {
                has_positive_exposed = true;
            }
        }
    }
    if !has_positive_exposed {
        return Err(finstack_quant_core::Error::Validation(
            "Z-spread requires at least one positive exposed cashflow after settlement".into(),
        ));
    }
    if target_pv.amount() <= immediate_cash {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Z-spread dirty target ({}) must exceed immediate settlement cash ({immediate_cash})",
            target_pv.amount()
        )));
    }

    let objective = |z: f64| -> Result<f64> {
        let mut pv = finstack_quant_core::math::summation::NeumaierAccumulator::new();
        for &(t, df, amount) in &cached_flows {
            let factor = if t <= 0.0 {
                1.0
            } else {
                compounding.spread_discount_factor(df, t, z)?
            };
            pv.add(amount * factor)?;
        }
        Ok(pv.get_total()? - target_pv.amount())
    };

    // Checked Brent within the explicit finite bracket — no hidden widening.
    let solver = BrentSolver::new(Z_SPREAD_SOLVER_TOLERANCE, 100)?;
    let z_spread = solver.solve_in_bracket(objective, bracket_low, bracket_high)?;
    let residual = objective(z_spread)?;
    let residual_tol = (target_pv.amount().abs() * 1e-6).max(1e-6);
    if !residual.is_finite() || residual.abs() > residual_tol {
        return Err(finstack_quant_core::Error::Validation(format!(
            "structured-credit Z-spread native-currency residual {residual} exceeds tolerance {residual_tol}"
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
    if t <= 0.0 {
        return Ok(0.0);
    }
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

/// Analytic spread convexity of a tranche's cashflows at `z_spread` (years²).
///
/// Exact second derivative `(1 / PV) · Σ CF_i · ∂²D_i(s)/∂s²` evaluated at
/// `s = z_spread` under the deal's quote compounding:
/// - `Periodic(m)`: `∂²D/∂s² = t · (t + 1/m) · D(s) / (1 + (z₀ + s)/m)²`
/// - `Continuous`: `∂²D/∂s² = t² · D(s)`
/// - `Simple`: `∂²D/∂s² = 2 · t² · D(s) / (1/df + s·t)²`
///
/// # Arguments
///
/// * `cashflows` - The dated cashflows for the tranche
/// * `discount_curve` - The discount curve for PV calculation
/// * `z_spread` - The Z-spread in decimal (not basis points)
/// * `as_of` - The settlement date; flows on or before it are excluded
/// * `compounding` - Quote compounding of the spread
///
/// # Errors
///
/// Returns an error if a year fraction or discount factor cannot be computed,
/// or if the spread-discounted PV is not positive.
pub(crate) fn calculate_tranche_spread_convexity(
    cashflows: &[(Date, Money)],
    discount_curve: &DiscountCurve,
    z_spread: f64,
    as_of: Date,
    compounding: Compounding,
) -> Result<f64> {
    let mut pv_acc = finstack_quant_core::math::summation::NeumaierAccumulator::new();
    let mut d2_acc = finstack_quant_core::math::summation::NeumaierAccumulator::new();
    for (t, df, amount) in discounted_flows(cashflows, discount_curve, as_of)? {
        let d = compounding.spread_discount_factor(df, t, z_spread)?;
        let cf_pv = amount * d;
        pv_acc.add(cf_pv)?;
        if t <= 0.0 {
            continue;
        }
        let d2_weight = match compounding {
            Compounding::Periodic(m) => {
                let m_f = f64::from(m.get());
                let g = df.powf(-1.0 / (m_f * t)) + z_spread / m_f;
                if !g.is_finite() || g <= 0.0 {
                    return Err(finstack_quant_core::Error::Validation(
                        "spread convexity requires a positive compounding base".into(),
                    ));
                }
                t * (t + 1.0 / m_f) / (g * g)
            }
            Compounding::Continuous => t * t,
            Compounding::Simple => {
                let denom = z_spread.mul_add(t, df.recip());
                if !denom.is_finite() || denom <= 0.0 {
                    return Err(finstack_quant_core::Error::Validation(
                        "spread convexity requires a positive simple base".into(),
                    ));
                }
                2.0 * t * t / (denom * denom)
            }
        };
        d2_acc.add(cf_pv * d2_weight)?;
    }
    let pv = pv_acc.get_total()?;
    if !pv.is_finite() || pv <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "spread convexity requires positive spread-discounted PV, got {pv}"
        )));
    }
    Ok(d2_acc.get_total()? / pv)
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
/// discount/projection market data is unavailable, or the spread solve fails.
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
    let entitled = quote.entitled_flows(deal, &cashflows.cashflows);

    let z_spread_bp = calculate_tranche_z_spread(
        &entitled,
        discount_curve.as_ref(),
        target_pv,
        quote.settlement,
        deal.quote_compounding,
    )?;

    Ok(checked_discount_margin_bp(z_spread_bp)? * ONE_BASIS_POINT)
}

/// Validate that a floater's solved discount margin (in bp) is finite.
///
/// # Arguments
///
/// * `z_spread_bp` - Solved additive discount spread of the floater's
///   projected cashflows, in basis points.
///
/// # Errors
///
/// Returns `Error::Validation` when the spread is non-finite.
pub(crate) fn checked_discount_margin_bp(z_spread_bp: f64) -> Result<f64> {
    if !z_spread_bp.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Discount margin must be finite, got {z_spread_bp} bp"
        )));
    }
    Ok(z_spread_bp)
}

/// Assign year fraction `t` to its covering upper-bound cash band index:
/// the smallest bucket `i` with `t <= buckets[i]`, or the last bucket when
/// `t` exceeds the final grid point.
fn locate_cash_band(t: f64, buckets: &[f64]) -> usize {
    buckets
        .iter()
        .position(|&upper| t <= upper)
        .unwrap_or(buckets.len() - 1)
}

/// Key-rate (bucketed) CS01 calculator for structured credit.
///
/// Attributes each cashflow's 1 bp Z-spread CS01 contribution to the covering
/// upper-bound standard tenor cash band (replaces triangular linear splitting
/// so each cashflow resides in a single band and the sum reconciles exactly to
/// parallel CS01).
pub struct BucketedCs01Calculator;

impl MetricCalculator for BucketedCs01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        use finstack_quant_valuations_core::metrics::{
            STANDARD_BUCKETS_YEARS, format_bucket_label,
        };

        let base_spread = cs01_anchor(context)?;
        let quote = super::super::quote::SettlementQuote::from_context(context)?;
        let deal = crate::structured_credit::metrics::metric_deal(context)?;
        let disc = context
            .curves
            .get_discount(deal.discount_curve_id.as_str())?;
        let entitled = quote.entitled_flows(deal, context.require_cashflows()?);
        let cached = discounted_flows(&entitled, &disc, quote.settlement)?;

        // Assign each positive-time cashflow's z-spread CS01 contribution to
        // its covering upper-bound tenor band.
        let buckets = STANDARD_BUCKETS_YEARS;
        let mut bucket_pnl = vec![0.0_f64; buckets.len()];
        for flow in cached {
            if flow.0 <= 0.0 {
                continue;
            }
            let sens = spread_change(flow, base_spread, deal.quote_compounding)?;
            let idx = locate_cash_band(flow.0, &buckets);
            bucket_pnl[idx] += sens;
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
        )?;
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
        context
            .insert_computed(MetricId::DirtyPrice, 95.0)
            .expect("insert");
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
        // one-year receipt valued at 95 model (with explicit zero-Z opt-in) or
        // 90 quoted, evaluated offline as 100 / (1 + (z + s) / 4)^4.
        let mut zero_z_ctx = context_without_quote();
        // Without a quote or explicit zero_z_spread_cs01 opt-in, CS01 rejects.
        assert!(
            crate::STRUCTURED_CREDIT
                .metrics()
                .compute(&[MetricId::Cs01], &mut zero_z_ctx)
                .is_err()
        );
        let mut zero_z_deal = crate::structured_credit::metrics::metric_deal(&zero_z_ctx)
            .expect("deal")
            .clone();
        zero_z_deal.zero_z_spread_cs01 = true;
        let cashflows = zero_z_ctx.cashflows.take();
        let discount_curve_id = zero_z_ctx.discount_curve_id.take();
        let notional = zero_z_ctx.notional.take();
        let tagged_cashflows = zero_z_ctx.tagged_cashflows.take();
        let computed = std::mem::take(&mut zero_z_ctx.computed);
        zero_z_ctx.set_instrument(Arc::new(zero_z_deal));
        zero_z_ctx.cashflows = cashflows;
        zero_z_ctx.discount_curve_id = discount_curve_id;
        zero_z_ctx.notional = notional;
        zero_z_ctx.tagged_cashflows = tagged_cashflows;
        zero_z_ctx.computed = computed;
        for (mut context, quoted, expected) in [
            (zero_z_ctx, false, -0.009_378_377_489_215_28),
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
            context
                .insert_computed(MetricId::Cs01, -0.01)
                .expect("insert");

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
            let err = context
                .insert_computed(MetricId::Cs01, cs01)
                .expect_err("non-finite CS01 must be rejected at write boundary");
            assert!(
                err.to_string().contains("non-finite"),
                "error must identify non-finite value; got: {err}"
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

    #[test]
    fn analytic_spread_convexity_matches_independent_decimal_references() {
        let as_of = Date::from_calendar_date(2024, Month::January, 1).expect("date");
        let pay = as_of + time::Duration::days(730); // exact t = 2.0 on Act/365F
        let curve = DiscountCurve::flat(
            "USD-OIS",
            as_of,
            0.04,
            finstack_quant_core::dates::DayCount::Act365F,
        )
        .expect("curve");
        let flows = vec![(pay, Money::from((100_i64, Currency::USD)))];
        let z = 0.02;

        // 58-digit Python Decimal closed forms at t = 2.0, df = exp(-0.08), z = 0.02.
        for (comp, expected) in [
            (Compounding::SEMI_ANNUAL, 4.711_137_539_325_939),
            (Compounding::Continuous, 4.0),
            (Compounding::Simple, 6.340_280_460_076_896),
        ] {
            let actual =
                calculate_tranche_spread_convexity(&flows, &curve, z, as_of, comp).expect("conv");
            assert!(
                (actual - expected).abs() < 1e-12,
                "{comp:?}: {actual} vs {expected}"
            );
        }

        let err =
            calculate_tranche_spread_convexity(&[], &curve, z, as_of, Compounding::SEMI_ANNUAL)
                .expect_err("zero PV must error");
        assert!(err.to_string().contains("positive"), "{err}");
    }

    #[test]
    fn z_spread_rejects_negative_cashflows_and_accepts_wide_spreads() {
        let as_of = Date::from_calendar_date(2024, Month::January, 1).expect("date");
        let pay = as_of + time::Duration::days(365); // exact t = 1.0 on Act/365F
        let curve = DiscountCurve::flat(
            "USD-OIS",
            as_of,
            0.04,
            finstack_quant_core::dates::DayCount::Act365F,
        )
        .expect("curve");

        let neg = vec![(pay, Money::new(-10.0, Currency::USD).expect("money"))];
        assert!(
            calculate_tranche_z_spread(
                &neg,
                &curve,
                Money::from((50_i64, Currency::USD)),
                as_of,
                Compounding::SEMI_ANNUAL,
            )
            .is_err()
        );

        // 58-digit Python Decimal PV at z = 10_000 bp (1.0 decimal), Periodic(2), t = 1.0.
        let pos = vec![(pay, Money::from((100_i64, Currency::USD)))];
        let target = Money::new(43.271_084_294_505_52, Currency::USD).expect("money");
        let z_bp =
            calculate_tranche_z_spread(&pos, &curve, target, as_of, Compounding::SEMI_ANNUAL)
                .expect("wide spread must not be capped at 5000bp");
        assert!((z_bp - 10_000.0).abs() < 1e-4, "z_bp={z_bp}");
    }
}
