use super::state::SimulationState;
use crate::structured_credit::types::{PoolState, StructuredCredit, Tranche};
use finstack_quant_cashflows::builder::{
    RatePublication, project_index_rate, rate_publication_date, term_index_interval,
    term_reset_date, validate_projection_tenor,
};
use finstack_quant_core::Result;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DayCount, DayCountContext, WEEKENDS_ONLY_ID, calendar_by_id_strict,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::fixings;
use finstack_quant_core::market_data::term_structures::ForwardCurve;

use finstack_quant_core::math::units::BASIS_POINTS_PER_UNIT;

/// Convert a month count to `i32`, returning a validation error on overflow.
pub(super) fn months_i32(months: u32, label: &str) -> Result<i32> {
    i32::try_from(months).map_err(|_| {
        finstack_quant_core::Error::Validation(format!("{label} exceed supported range"))
    })
}

/// Fixing date of the collateral coupon period starting at `accrual_start`, and
/// whether the index has published that fixing by the valuation date.
///
/// # Arguments
///
/// * `index_id` - Collateral index, named by its forward curve.
/// * `context` - Market data recording which benchmarks have published on
///   `as_of`.
/// * `accrual_start` - Coupon period start the reset lag counts back from.
/// * `reset_lag_days` - Business days before `accrual_start` on the index's
///   publication calendar; weekends only for an index without published
///   conventions.
/// * `as_of` - Valuation date separating published from pending fixings.
pub(crate) fn collateral_reset(
    index_id: &str,
    context: &MarketContext,
    accrual_start: Date,
    reset_lag_days: i32,
    as_of: Date,
) -> Result<(Date, bool)> {
    let convention = RatePublication::resolve(index_id)?.get_term_market_convention();
    let fixing_date = term_reset_date(index_id, accrual_start, reset_lag_days, convention, None)?;
    let publication = rate_publication_date(index_id, fixing_date)?;
    let published = publication < as_of
        || (publication == as_of && context.get_fixing_published(index_id, as_of));
    Ok((fixing_date, published))
}

/// Project the term index that fixes on `fixing_date`, over its own value
/// dates and on its own annualization basis.
///
/// A registered benchmark takes both from its published conventions. An index
/// without published conventions is a deposit from the coupon period start
/// over the curve's tenor, annualized on the coupon's basis.
///
/// # Arguments
///
/// * `fwd` - Projection curve naming the index and carrying its `index_tenor`.
/// * `fixing_date` - Date the index fixes.
/// * `accrual_start` - Start of the coupon period the fixing applies to.
/// * `coupon_day_count` - Coupon accrual basis.
pub(crate) fn project_term_index(
    fwd: &ForwardCurve,
    fixing_date: Date,
    accrual_start: Date,
    coupon_day_count: DayCount,
) -> Result<f64> {
    let index_id = fwd.id().as_str();
    let tenor = fwd.index_tenor().ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "Forward curve '{index_id}' requires explicit index_tenor metadata for structured-credit term projection"
        ))
    })?;
    validate_projection_tenor(index_id, None, fwd)?;
    let calendar = calendar_by_id_strict(WEEKENDS_ONLY_ID)?;
    let deposit_end = tenor.add_to_date(
        accrual_start,
        Some(calendar),
        BusinessDayConvention::ModifiedFollowing,
    )?;
    let deposit_accrual =
        coupon_day_count.year_fraction(accrual_start, deposit_end, DayCountContext::default())?;
    let (start, end, accrual) = term_index_interval(
        index_id,
        None,
        None,
        fixing_date,
        (accrual_start, deposit_end, deposit_accrual),
        calendar,
    )?;
    project_index_rate(fwd, start, end, accrual)
}

/// Contractual coupon inputs for one floating collateral asset.
#[derive(Clone, Copy)]
pub(crate) struct CollateralCoupon {
    /// Current all-in coupon used for a past reset without recorded fixings.
    pub(crate) fallback_all_in_rate: f64,
    /// Spread over the reference index, in basis points; absent means zero.
    pub(crate) spread_bp: Option<f64>,
    /// Coupon accrual basis, independent of the curve clock and of the
    /// published basis of a registered index.
    pub(crate) day_count: DayCount,
    /// Decimal floor applied to the index before adding the spread.
    pub(crate) index_floor_rate: Option<f64>,
    /// Business days before the period start on which the index fixes.
    pub(crate) reset_lag_days: i32,
}

impl CollateralCoupon {
    /// Coupon terms of pool-state row `i`.
    ///
    /// # Arguments
    ///
    /// * `pool` - Simulation pool state holding the per-row coupon terms.
    /// * `i` - Row index into `pool`.
    ///
    /// # Errors
    ///
    /// Returns a validation error when the row carries no `reset_lag_days`.
    pub(crate) fn for_row(pool: &PoolState, i: usize) -> Result<Self> {
        Ok(Self {
            fallback_all_in_rate: pool.rates[i],
            spread_bp: pool.spread_bp[i],
            day_count: pool.day_counts[i],
            index_floor_rate: pool.index_floors[i],
            reset_lag_days: crate::structured_credit::types::pool::require_reset_lag(
                &pool.ids[i],
                pool.reset_lags[i],
            )?,
        })
    }
}

/// Resolve an asset's all-in coupon without re-projecting an already-reset
/// period. The pool's stored `rate` is the contractual current coupon and is
/// therefore the authoritative fallback when no historical fixing series is
/// supplied for a reset before the valuation date.
///
/// # Arguments
///
/// * `fwd` - Projection curve identifying the index and `index_tenor` metadata.
/// * `context` - Market data supplying historical fixings for already-reset coupons.
/// * `accrual_start` - Start date of the collateral coupon period.
/// * `coupon` - Contractual accrual, spread, floor, reset lag, and current
///   all-in coupon terms.
/// * `rate_shift` - Additive decimal-rate shift applied only to projected index
///   rates, before the index floor and contractual spread.
/// * `as_of` - Valuation date separating published from projected resets.
pub(crate) fn collateral_asset_rate_for_period(
    fwd: &ForwardCurve,
    context: &MarketContext,
    accrual_start: Date,
    coupon: CollateralCoupon,
    rate_shift: f64,
    as_of: Date,
) -> Result<f64> {
    let spread = coupon.spread_bp.unwrap_or(0.0) / BASIS_POINTS_PER_UNIT;
    // The floor applies to the index before the spread (`FloatingRateSpec`
    // convention), so a floored loan pays `max(index, floor) + spread`.
    let floored = |index: f64| {
        coupon
            .index_floor_rate
            .map_or(index, |floor| index.max(floor))
    };
    let index_id = fwd.id().as_str();
    let (fixing_date, published) = collateral_reset(
        index_id,
        context,
        accrual_start,
        coupon.reset_lag_days,
        as_of,
    )?;
    if published {
        if let Ok(series) = fixings::get_fixing_series(context, index_id) {
            let fixing = fixings::require_fixing_value_exact(Some(series), index_id, fixing_date)?;
            // A PAST fixing is observed, not projected: the simulated path
            // cannot retroactively change it, so no shift applies.
            return Ok(floored(fixing) + spread);
        }
        return Ok(coupon.fallback_all_in_rate);
    }

    // Shift the PROJECTED forward, so a floating asset's coupon follows
    // the simulated rate path. Floored at zero — a deeply negative shift must
    // not manufacture a negative all-in coupon.
    let index = project_term_index(fwd, fixing_date, accrual_start, coupon.day_count)?;
    Ok((floored(index + rate_shift) + spread).max(0.0))
}

/// Live collateral weighted-average coupon from the *current* pool state:
/// balance-weighted all-in coupon over every performing (non-defaulted,
/// positive-balance) asset, floating rows at their projected index-plus-spread
/// rate. Unlike [`crate::structured_credit::AssetPool::wac`]
/// (fixed-rate collateral only) this is the net-WAC cap base, so it tracks
/// collateral that has amortized, prepaid or defaulted heterogeneously instead
/// of being frozen at closing. Returns `0.0` for an empty/exhausted performing
/// pool.
pub(super) fn current_collateral_wac(
    state: &SimulationState,
    context: &MarketContext,
    period_start: Date,
) -> Result<f64> {
    let mut weighted = 0.0_f64;
    let mut balance = 0.0_f64;
    for i in 0..state.pool_state.len() {
        if state.pool_state.defaulted[i] {
            continue;
        }
        let b = state.pool_state.balances[i];
        if b <= 0.0 {
            continue;
        }
        let all_in_rate = if let Some(curve_idx) = state.pool_state.curve_indices[i] {
            let curve_id = &state.pool_state.unique_curves[curve_idx];
            let fwd = context.get_forward(curve_id)?;
            collateral_asset_rate_for_period(
                fwd.as_ref(),
                context,
                period_start,
                CollateralCoupon::for_row(&state.pool_state, i)?,
                state.floating_rate_shift,
                state.valuation_date,
            )?
        } else {
            state.pool_state.rates[i]
        };
        let all_in_rate =
            state.pool_state.rate_floors[i].map_or(all_in_rate, |floor| all_in_rate.max(floor));
        weighted += all_in_rate * b;
        balance += b;
    }
    if balance > 0.0 {
        Ok(weighted / balance)
    } else {
        Ok(0.0)
    }
}

/// Live available-funds cap rate: the current collateral WAC
/// ([`current_collateral_wac`]) less the AFC spec's net-WAC fee load (servicing
/// plus trustee bp ranking ahead of the capped interest). Returns `0.0` when no
/// AFC rule is configured (cap unused).
pub(super) fn live_afc_cap_rate(
    instrument: &StructuredCredit,
    state: &SimulationState,
    context: &MarketContext,
    period_start: Date,
) -> Result<f64> {
    match instrument
        .waterfall_rules
        .as_ref()
        .and_then(|rules| rules.afc.as_ref())
    {
        Some(afc) => Ok((current_collateral_wac(state, context, period_start)?
            - afc.net_wac_fee_bp.unwrap_or(0.0) / BASIS_POINTS_PER_UNIT)
            .max(0.0)),
        None => Ok(0.0),
    }
}

/// Current-period interest due on one tranche: `balance · coupon · accrual`,
/// with the coupon capped at `afc_cap` when `afc_capped` is set (available-funds
/// cap). Single source of truth for tranche interest-due, shared by the
/// excess-spread surplus check and the Step-5 interest recording so the two
/// cannot diverge on day-count, index fixing, or the AFC cap.
pub(super) fn tranche_period_interest_due(
    tranche: &Tranche,
    balance: f64,
    dates: TrancheAccrualDates,
    context: &MarketContext,
    afc_cap: f64,
    afc_capped: bool,
    rate_shift: f64,
) -> Result<f64> {
    let accrual =
        tranche
            .day_count
            .year_fraction(dates.start, dates.end, DayCountContext::default())?;
    let raw = tranche
        .coupon
        .get_rate(tranche.term_request(dates.start, dates.end, dates.valuation, Some(context))?)?
        .as_f64();
    // Shift FLOATING tranche coupons onto the simulated rate path so a
    // floating-rate note's coupon and its discount factors move together. A
    // fixed coupon is contractual and unaffected. Floored at zero so a deeply
    // negative path cannot manufacture a negative coupon.
    let raw = match tranche.coupon {
        finstack_quant_cashflows::builder::RateSpec::Floating(_) => (raw + rate_shift).max(0.0),
        finstack_quant_cashflows::builder::RateSpec::Fixed { .. } => raw,
    };
    // The AFC cap is applied AFTER the shift: the cap tracks the collateral's
    // net WAC, which is itself shifted, so capping the unshifted rate would
    // compare quantities measured on different rate paths.
    let rate = if afc_capped { raw.min(afc_cap) } else { raw };
    Ok(balance * rate * accrual)
}

#[derive(Clone, Copy)]
pub(super) struct TrancheAccrualDates {
    pub(super) start: Date,
    pub(super) end: Date,
    pub(super) valuation: Date,
}

#[derive(Clone, Copy)]
pub(super) struct SimulationPeriod {
    pub(super) accrual_start: Date,
    pub(super) accrual_end: Date,
    pub(super) payment: Date,
    pub(super) valuation: Date,
    /// The deal is called or cleaned up on this payment date: reinvestment is
    /// suspended and the equity residual is withheld so it joins the
    /// redemption proceeds.
    pub(super) redemption: bool,
}

// Date helpers for structured-credit floating-rate periods.
