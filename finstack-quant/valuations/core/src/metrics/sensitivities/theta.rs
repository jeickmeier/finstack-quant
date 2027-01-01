//! Shared utilities for theta (time decay) calculations.
//!
//! Provides date rolling, and a generic theta calculator that
//! works for any instrument implementing the `Instrument` trait.
//!
//! Horizons are rolled without silently clamping past expiry or termination
//! dates (Rec 13 Cl. 1).
//!
//! # How Theta is Calculated
//!
//! Theta represents the total carry (profit/loss) from holding an instrument over a time period:
//!
//! ```text
//! Theta = PV(t + period) - PV(t) + Cashflows(t, t + period)
//! ```
//!
//! Where:
//! - `PV(t)` = present value at valuation date (base value)
//! - `PV(t + period)` = present value at rolled forward date
//! - `Cashflows(t, t + period)` = sum of net cashflows during the period (signed canonical schedule)
//!
//! ## Components
//!
//! 1. **Pull-to-par effect**: Change in present value due to passage of time
//!    - For bonds: Price converges to par as maturity approaches
//!    - For options: Time value decays (typically negative theta)
//!
//! 2. **Cashflows**: Interest, coupons, or other payments during the period
//!    - Bonds: Accrued interest, coupon payments
//!    - Swaps: Net interest payments
//!    - Options: Usually zero (no interim cashflows)
//!
//! ## Market Held Fixed
//!
//! Theta rolls only the valuation date: the market is held fixed. Curves
//! are conditioned with `MarketContext::condition`, and spot, volatility and
//! every other quote stay at their `as_of` values. A path-dependent
//! instrument therefore observes the `as_of` spot over the whole horizon.
//! Before the rolled repricing, the calculator asks the
//! instrument for that observation state through
//! [`Instrument::theta_observed_state`](crate::instruments::Instrument::theta_observed_state):
//!
//! - Barrier and touch options whose monitoring window the roll enters (FX
//!   barrier, FX touch, and equity barriers with a discrete observation in the
//!   roll or a roll to expiry) record the barrier as breached only if it
//!   already was or the `as_of` spot is at or beyond it. Before expiry, a
//!   continuously monitored equity barrier needs no recorded state: its
//!   pricer reads a breach from the held spot.
//! - Scheduled fixings inside the roll (Asian averaging dates, autocallable
//!   observations, cliquet resets, equity total return swap resets) record
//!   the `as_of` spot, and a trade struck
//!   at `as_of` records that spot as its strike-set level.
//! - A commodity Asian or commodity swap records, for each averaging date
//!   inside the roll, the `as_of` price curve's price for that date: the curve
//!   is dated and is not rolled. A commodity forward the roll delivers takes
//!   its `as_of` forward price the same way, and an option on a future the
//!   roll expires observes its quoted futures price. An NDF whose fixing date the roll passes fixes at the `as_of`
//!   spot, or at its `quoted_forward` when it carries one.
//!
//! A European equity or FX option priced with Black holds its opening
//! effective volatility as an implied-volatility quote, so the roll reads no
//! new point of the surface (a delta-quoted FX surface prices only on its own
//! clock date). A Black quanto option holds both opening effective
//! volatilities, including the FX quote at the opening ATM forward.
//!
//! Autocallables and cliquets under term GBM hold the opening quote grid
//! fixed in time to expiry. The selected surface's clock moves with the
//! valuation date, retaining its day count and calendar. A scalar volatility
//! override continues to use the model clock without reading a surface.
//!
//! A European swaption backed by a dated SABR cube holds the admitted opening
//! quote at its contractual expiry and tenor, preserving the cube's original
//! clock and displacement. Its rolled pricing formula uses the remaining
//! option time and the conditioned rates.
//!
//! The `as_of` valuation and the period cash use the instrument unchanged,
//! and ordinary pricing still requires recorded state for past observations.
//! Coupon fixings the roll crosses are projected from the pre-roll cashflow
//! schedule and written into the rolled market. The opening publication phase
//! determines which rates are already known. A later release uses the opening
//! forecast even when the input series includes it. Historical price series are not extended: an
//! instrument that reads one gets its rolled observations only through
//! `theta_observed_state`.
//!
//! ## Sign Convention
//!
//! - **Negative theta**: Instrument loses value over time (e.g., long options)
//! - **Positive theta**: Instrument gains value over time (e.g., short options, carry trades)
//! - **Zero theta**: No time-dependent value change (rare)

use crate::metrics::period_cash::collect_period_cash_cached;
use finstack_quant_core::Result;
use finstack_quant_core::dates::{BusinessDayConvention, Date, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;

/// Explicit theta horizon from `metric_pricing_overrides.theta_period`, if supplied.
///
/// # Arguments
///
/// * `context` - Metric context carrying optional metric pricing overrides.
#[must_use]
pub fn theta_period_explicit(context: &crate::metrics::MetricContext) -> Option<Tenor> {
    context
        .get_metric_pricing_overrides()
        .and_then(|po| po.theta_period)
}

/// Theta horizon for a metric context: explicit `metric_pricing_overrides.theta_period`,
/// else the `Standard` risk profile's `"1D"` horizon stamped in
/// [`SensitivityBumps::horizon_period`](crate::results::SensitivityBumps::horizon_period).
///
/// # Arguments
///
/// * `context` - Metric context carrying optional metric pricing overrides.
pub fn theta_period(context: &crate::metrics::MetricContext) -> Tenor {
    theta_period_explicit(context).unwrap_or_else(Tenor::daily)
}

/// Calculate the rolled forward date for theta calculation.
///
/// Advances the base date by the specified period without silently clamping
/// past `expiry_date` (Rec 13 Cl. 1). Callers requiring an explicit expiry
/// bound (such as pre-delivery futures or TBAs) enforce it themselves.
///
/// Notes:
/// - Day and week tenors are fixed day increments.
/// - Month and year tenors are **calendar** month/year rolls (EOM-aware).
///
/// # Arguments
/// * `base_date` - Starting valuation date
/// * `period` - Theta horizon (`metric_pricing_overrides.theta_period`), e.g. 1D, 1W, 1M
/// * `_expiry_date` - Optional instrument expiry or termination date (retained
///   in the signature for callers; never used to silently clamp the horizon)
///
/// # Returns
/// The unadjusted rolled forward date.
///
/// # Calendar vs. Day Rolling
///
/// Month and year tenors use **EOM-aware calendar arithmetic** via
/// `add_months`; day tenors add a fixed number of days. These differ at
/// month boundaries:
///
/// - From `2025-01-31`, `1M` rolls to `2025-02-28` (EOM clamped).
/// - From `2025-01-31`, `30D` rolls to `2025-03-02`.
///
/// # Errors
///
/// Returns an error when date arithmetic fails or the period does not advance
/// strictly past `base_date`.
pub fn calculate_theta_date(
    base_date: Date,
    period: Tenor,
    _expiry_date: Option<Date>,
) -> Result<Date> {
    let rolled_date = period.add_to_date(base_date, None, BusinessDayConvention::Unadjusted)?;

    if rolled_date <= base_date {
        return Err(finstack_quant_core::Error::Validation(format!(
            "theta horizon '{period}' must advance strictly past base date {base_date}, got {rolled_date}"
        )));
    }

    Ok(rolled_date)
}

/// Last economic payment or contractual expiry, whichever is later.
/// Cashflow dates retain business-day adjustment and payment lag; option
/// exercise expiry remains unchanged on the instrument itself.
pub(crate) fn theta_termination_date(
    context: &mut crate::metrics::MetricContext,
) -> Result<Option<Date>> {
    context
        .instrument
        .last_payment_date(&context.curves, context.as_of)
}

/// Value of an instrument at the end of a carry roll with the market held fixed.
///
/// Reprices at `rolled_date` the copy that
/// [`Instrument::theta_observed_state`](crate::instruments::Instrument::theta_observed_state)
/// returns (the observations and opening quotes held over the roll, such as
/// the opening spot or an equity option's opening volatility), or the
/// instrument itself when it returns `None`. Theta and the scenario time roll
/// both value the end of their window here. See the module docs, "Market
/// Held Fixed".
///
/// # Arguments
///
/// * `instrument` - Instrument as held at `as_of`.
/// * `opening_market` - Unrolled market at `as_of`; supplies the spot and
///   quotes the observation state holds.
/// * `rolled_market` - Market the rolled value is priced on: the caller's
///   market with its curves conditioned onto `rolled_date` and any crossed
///   coupon fixings recorded.
/// * `as_of` - Opening valuation date of the roll.
/// * `rolled_date` - End of the roll, after `as_of` and no later than the
///   instrument's last payment date.
/// * `model` - Pricing model of the roll; decides which opening quotes are
///   held (for example, a Black-76 equity option holds its opening vol).
/// * `price` - Prices an instrument on a market at a date in the caller's
///   pricing path; theta passes its metric dispatch, the time roll
///   `Instrument::value`.
///
/// # Errors
///
/// Returns an error when the observation state cannot be resolved from
/// `opening_market` or when `price` fails.
pub fn rolled_value(
    instrument: &dyn crate::instruments::Instrument,
    opening_market: &MarketContext,
    rolled_market: &MarketContext,
    as_of: Date,
    rolled_date: Date,
    model: crate::pricer::ModelKey,
    price: &dyn Fn(&dyn crate::instruments::Instrument, &MarketContext, Date) -> Result<Money>,
) -> Result<Money> {
    // Spot is held at its as-of level, so the observation state over the roll
    // is the one that spot implies.
    let observed = instrument.theta_observed_state(opening_market, as_of, rolled_date, model)?;
    let held = observed.as_deref().unwrap_or(instrument);
    let mut market = std::borrow::Cow::Borrowed(rolled_market);
    // Conditioning curves leaves volatility clocks unchanged. Re-anchor an
    // opening-origin surface clock onto `rolled_date` when pricing reads a
    // surface directly (no scalar `implied_volatility` override). Scenario rolls
    // may already have moved the clock. A live pricer still rejects a missing
    // or stale source, while a fixed payment needs no surface.
    if held
        .get_instrument_pricing_overrides()
        .is_none_or(|o| o.market_quotes.implied_volatility.is_none())
    {
        let ids = held.market_dependencies()?.unique_vol_surface_ids();
        for (id, surface) in rolled_market.surfaces_iter() {
            if ids.contains(id)
                && let Some(clock) = surface.expiry_clock()
                && clock.get_reference_date() == as_of
            {
                let next = finstack_quant_core::dates::VolatilityClock::new(
                    rolled_date,
                    clock.get_day_count(),
                    clock.get_context().clone(),
                )?;
                market
                    .to_mut()
                    .insert_surface_mut(surface.as_ref().clone().with_expiry_clock(next));
            }
        }
    }
    price(held, &market, rolled_date)
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct ThetaBreakdown {
    total: f64,
    carry: f64,
    roll_down: f64,
    /// Calendar days actually rolled across the unclamped theta horizon.
    horizon_days: f64,
}

fn compute_theta_breakdown(context: &mut crate::metrics::MetricContext) -> Result<ThetaBreakdown> {
    let expiry_date = theta_termination_date(context)?;
    let period = theta_period(context);

    let rolled_date = calculate_theta_date(context.as_of, period, expiry_date)?;

    if rolled_date <= context.as_of {
        tracing::warn!(
            as_of = %context.as_of,
            rolled_date = %rolled_date,
            "Theta calculation rolled to or before the valuation date; returning 0.0"
        );
        return Ok(ThetaBreakdown {
            total: 0.0,
            carry: 0.0,
            roll_down: 0.0,
            horizon_days: 0.0,
        });
    }

    // Reuse the context's base valuation (computed via the active pricing
    // dispatch at `context.as_of`) rather than repricing the unrolled state.
    let base_pv = context.base_value.amount();
    let base_currency = context.base_value.currency();

    let horizon_days = (rolled_date - context.as_of).whole_days();
    if expiry_date.is_some_and(|expiry| {
        context.as_of > expiry
            || (context.as_of == expiry && !context.instrument.includes_valuation_date_cashflows())
    }) {
        // Past last economic payment/termination with no remaining same-day claim:
        // opening PV, closing PV, and period cash are all zero while preserving the
        // requested unclamped horizon length (Rec 13 Cl. 1).
        return Ok(ThetaBreakdown {
            total: 0.0,
            carry: 0.0,
            roll_down: 0.0,
            horizon_days: horizon_days as f64,
        });
    }
    // Coupon fixings the roll crosses are projected from the pre-roll schedule
    // and written into the market before its curves condition onto `rolled_date`.
    let rolled_market = context
        .fixings_held_market(rolled_date)?
        .condition_from(context.as_of, rolled_date)?;
    let model = context
        .pricing_model()
        .unwrap_or_else(|| context.instrument.default_model());
    let reprice =
        |instrument: &dyn crate::instruments::Instrument, market: &MarketContext, as_of: Date| {
            context.reprice_instrument_money(instrument, market, as_of)
        };
    let rolled_pv = rolled_value(
        context.instrument.as_ref(),
        &context.curves,
        &rolled_market,
        context.as_of,
        rolled_date,
        model,
        &reprice,
    )?
    .amount();

    let start_date = context.as_of;
    let carry = collect_period_cash_cached(context, start_date, rolled_date, base_currency)?
        .total
        .amount();

    let roll_down = rolled_pv - base_pv;

    Ok(ThetaBreakdown {
        total: carry + roll_down,
        carry,
        roll_down,
        horizon_days: horizon_days as f64,
    })
}

fn store_theta_breakdown(
    context: &mut crate::metrics::MetricContext,
    breakdown: ThetaBreakdown,
) -> Result<()> {
    context.insert_computed(crate::metrics::MetricId::ThetaCarry, breakdown.carry)?;
    context.insert_computed(crate::metrics::MetricId::ThetaRollDown, breakdown.roll_down)?;
    // Stamp the realized horizon so consumers rescaling these period totals
    // (e.g. P&L attribution) can normalize instead of assuming 1 day.
    context.insert_computed(
        crate::metrics::MetricId::ThetaPeriodDays,
        breakdown.horizon_days,
    )
}

/// Universal theta calculator that works with any instrument via the Instrument trait.
///
/// Computes theta as the total carry from rolling the valuation date forward:
///   Theta = PV(end_date) - PV(start_date) + Sum(Cashflows from start to end)
///
/// This calculator works with `dyn Instrument` directly, using the trait's `value()` method,
/// and is registered as the default theta calculator for all instruments.
///
/// The market is held fixed over the horizon: `PV(end_date)` reprices the
/// instrument returned by `Instrument::theta_observed_state` (observation
/// state implied by the as-of spot), or the unchanged instrument when it
/// returns `None`. See the module docs, "Market Held Fixed".
#[derive(Default)]
pub struct GenericThetaAny;

impl crate::metrics::MetricCalculator for GenericThetaAny {
    fn calculate(&self, context: &mut crate::metrics::MetricContext) -> Result<f64> {
        let breakdown = compute_theta_breakdown(context)?;
        store_theta_breakdown(context, breakdown)?;
        Ok(breakdown.total)
    }
}

// Unit tests (internal helpers)

#[cfg(test)]
mod tests {
    use super::*;
    use time::Month;
    use time::macros::date;

    fn test_date() -> Date {
        date!(2025 - 01 - 01)
    }

    fn tenor(period: &str) -> Tenor {
        Tenor::parse(period).expect("valid theta period fixture")
    }

    // Theta date calculation

    #[test]
    fn calculate_theta_date_no_expiry() {
        let base = test_date();
        let rolled = calculate_theta_date(base, tenor("1D"), None).expect("roll 1D");
        let expected = Date::from_calendar_date(2025, Month::January, 2).expect("expected date");
        assert_eq!(rolled, expected);
    }

    #[test]
    fn calculate_theta_date_one_week() {
        let base = test_date();
        let rolled = calculate_theta_date(base, tenor("1W"), None).expect("roll 1W");
        let expected = Date::from_calendar_date(2025, Month::January, 8).expect("expected date");
        assert_eq!(rolled, expected);
    }

    #[test]
    fn calculate_theta_date_one_month() {
        let base = test_date();
        let rolled = calculate_theta_date(base, tenor("1M"), None).expect("roll 1M");
        let expected = Date::from_calendar_date(2025, Month::February, 1).expect("expected date");
        assert_eq!(rolled, expected);
    }

    #[test]
    fn calculate_theta_date_does_not_clamp_past_expiry() {
        let base = test_date();
        let expiry = Date::from_calendar_date(2025, Month::January, 5).expect("expiry date");

        let rolled = calculate_theta_date(base, tenor("1W"), Some(expiry))
            .expect("rolled_date > expiry must not be silently clamped");
        let expected = Date::from_calendar_date(2025, Month::January, 8).expect("expected date");
        assert_eq!(rolled, expected);
    }

    #[test]
    fn calculate_theta_date_before_expiry() {
        let base = test_date();
        let expiry = Date::from_calendar_date(2025, Month::February, 1).expect("expiry date");

        let rolled = calculate_theta_date(base, tenor("1D"), Some(expiry)).expect("roll 1D");
        let expected = Date::from_calendar_date(2025, Month::January, 2).expect("expected date");
        assert_eq!(rolled, expected);
    }

    #[test]
    fn calculate_theta_date_exactly_at_expiry() {
        let base = test_date();
        let expiry = Date::from_calendar_date(2025, Month::January, 31).expect("expiry date");

        let rolled = calculate_theta_date(base, tenor("30D"), Some(expiry)).expect("roll 30D");
        assert_eq!(rolled, expiry);
    }

    #[test]
    fn calculate_theta_date_already_past_expiry() {
        let base = Date::from_calendar_date(2025, Month::February, 1).expect("base date");
        let expiry = test_date();

        let rolled = calculate_theta_date(base, tenor("1D"), Some(expiry))
            .expect("base past expiry rolls forward without clamping backwards");
        assert_eq!(
            rolled,
            Date::from_calendar_date(2025, Month::February, 2).expect("expected date")
        );
    }

    #[test]
    fn calculate_theta_date_various_periods() {
        let base = test_date();

        let rolled_3m = calculate_theta_date(base, tenor("3M"), None).expect("roll 3M");
        assert_eq!(
            rolled_3m,
            Date::from_calendar_date(2025, Month::April, 1).expect("expected date")
        );

        let rolled_1y = calculate_theta_date(base, tenor("1Y"), None).expect("roll 1Y");
        assert_eq!(
            rolled_1y,
            Date::from_calendar_date(2026, Month::January, 1).expect("expected date")
        );
    }

    #[test]
    fn theta_workflow_short_dated_expiry_rolls_without_clamp() {
        let base = test_date();
        let expiry = Date::from_calendar_date(2025, Month::January, 6).expect("expiry date");

        let theta_date_1d = calculate_theta_date(base, tenor("1D"), Some(expiry)).expect("roll 1D");
        assert_eq!(
            theta_date_1d,
            Date::from_calendar_date(2025, Month::January, 2).expect("expected date")
        );

        let theta_date_1w = calculate_theta_date(base, tenor("1W"), Some(expiry)).expect("roll 1W");
        assert_eq!(
            theta_date_1w,
            Date::from_calendar_date(2025, Month::January, 8).expect("expected date")
        );
    }
}
