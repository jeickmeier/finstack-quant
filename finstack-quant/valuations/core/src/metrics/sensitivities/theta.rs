//! Shared utilities for theta (time decay) calculations.
//!
//! Provides date rolling, and a generic theta calculator that
//! works for any instrument implementing the `Instrument` trait.
//!
//! When an instrument expires before the theta period ends, theta is automatically
//! capped at the expiry date.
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
//! fixed at its calendar expiries. Date-aligned expiry coordinates move with
//! the valuation date, retaining the clock's day count and calendar; numeric
//! nodes that do not identify a calendar date retain their coordinates. A
//! scalar volatility override continues to use the model clock without
//! reading a surface.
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

/// Theta horizon for a metric context: `metric_pricing_overrides.theta_period`,
/// else one day.
pub fn theta_period(context: &crate::metrics::MetricContext) -> Tenor {
    context
        .get_metric_pricing_overrides()
        .and_then(|po| po.theta_period)
        .unwrap_or_else(Tenor::daily)
}

/// Calculate the rolled forward date for theta calculation.
///
/// Advances the base date by the specified period, but caps at the expiry date if the
/// instrument expires before the period ends.
///
/// Notes:
/// - Day and week tenors are fixed day increments.
/// - Month and year tenors are **calendar** month/year rolls (EOM-aware).
///
/// # Arguments
/// * `base_date` - Starting valuation date
/// * `period` - Theta horizon (`metric_pricing_overrides.theta_period`), e.g. 1D, 1W, 1M
/// * `expiry_date` - Optional instrument expiry date
///
/// # Returns
/// The rolled forward date, capped at expiry if applicable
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
/// Returns an error when a month or year count cannot be represented for
/// date arithmetic.
pub fn calculate_theta_date(
    base_date: Date,
    period: Tenor,
    expiry_date: Option<Date>,
) -> Result<Date> {
    let rolled_date = period.add_to_date(base_date, None, BusinessDayConvention::Unadjusted)?;

    // Cap at expiry if instrument expires before the rolled date
    if let Some(expiry) = expiry_date
        && rolled_date > expiry
    {
        return Ok(expiry);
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
    // Conditioning curves leaves volatility clocks unchanged. Re-anchor only
    // an opening-origin grid used by the selected term-GBM law. Scenario rolls
    // may already have moved the clock. A live pricer still rejects a missing
    // or stale source, while a fixed payment needs no surface.
    use crate::pricer::{InstrumentType, ModelKey};
    if model == ModelKey::MonteCarloGBM
        && matches!(
            held.key(),
            InstrumentType::Autocallable | InstrumentType::CliquetOption
        )
        && held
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
                let rolled_surface = roll_vol_surface(surface, clock, next, rolled_date)?;
                market.to_mut().insert_surface_mut(rolled_surface);
            }
        }
    }
    price(held, &market, rolled_date)
}

fn roll_vol_surface(
    surface: &finstack_quant_core::market_data::surfaces::VolSurface,
    opening_clock: &finstack_quant_core::dates::VolatilityClock,
    next_clock: finstack_quant_core::dates::VolatilityClock,
    rolled_date: Date,
) -> Result<finstack_quant_core::market_data::surfaces::VolSurface> {
    use finstack_quant_core::market_data::surfaces::VolSurface;

    if surface.is_flat() {
        return Ok(surface.clone().with_expiry_clock(next_clock));
    }

    let (_, secondary_count) = surface.grid_shape();
    let retained_rows: Vec<(usize, f64)> = surface
        .expiries()
        .iter()
        .copied()
        .enumerate()
        .map(|(row, expiry)| {
            let remaining = match source_expiry_date(opening_clock, expiry)? {
                Some(date) => next_clock.expiry_time(date)?,
                None => expiry,
            };
            Ok((row, remaining))
        })
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .filter(|(_, remaining)| *remaining > 0.0)
        .collect();
    if retained_rows.is_empty() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "volatility surface '{}' has no unexpired quotes after rolling to {rolled_date}",
            surface.id()
        )));
    }

    let expiries: Vec<f64> = retained_rows.iter().map(|(_, expiry)| *expiry).collect();
    let mut builder = VolSurface::builder(surface.id().as_str())
        .expiries(&expiries)
        .secondary_values(surface.secondary_values())
        .secondary_axis(surface.secondary_axis())
        .quote_type(surface.quote_type())
        .interpolation_mode(surface.interpolation_mode())
        .expiry_clock(next_clock);
    if let Some(displacements) = surface.displacements() {
        let rows: Vec<f64> = retained_rows
            .iter()
            .map(|(row, _)| displacements[*row])
            .collect();
        builder = builder.displacements(&rows);
    }
    for (row, _) in &retained_rows {
        let start = row * secondary_count;
        builder = builder.row(&surface.vols()[start..start + secondary_count]);
    }
    builder.build()
}

fn source_expiry_date(
    clock: &finstack_quant_core::dates::VolatilityClock,
    source_time: f64,
) -> Result<Option<Date>> {
    let reference = clock.get_reference_date();
    let mut lower = 0_i64;
    let mut upper = (source_time * 400.0).ceil() as i64 + 400;

    while clock.expiry_time(
        reference
            .checked_add(time::Duration::days(upper))
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "volatility expiry is outside the supported calendar range".into(),
                )
            })?,
    )? < source_time
    {
        upper = upper.checked_mul(2).ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "volatility expiry is outside the supported calendar range".into(),
            )
        })?;
    }

    while lower < upper {
        let middle = lower + (upper - lower) / 2;
        let date = reference
            .checked_add(time::Duration::days(middle))
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "volatility expiry is outside the supported calendar range".into(),
                )
            })?;
        if clock.expiry_time(date)? < source_time {
            lower = middle + 1;
        } else {
            upper = middle;
        }
    }

    let date = reference
        .checked_add(time::Duration::days(lower))
        .ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "volatility expiry is outside the supported calendar range".into(),
            )
        })?;
    let date_time = clock.expiry_time(date)?;
    let tolerance = 1e-12 * source_time.abs().max(1.0);
    Ok(((date_time - source_time).abs() <= tolerance).then_some(date))
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct ThetaBreakdown {
    total: f64,
    carry: f64,
    roll_down: f64,
    /// Calendar days actually rolled (theta_period capped at expiry).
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

fn store_theta_breakdown(context: &mut crate::metrics::MetricContext, breakdown: ThetaBreakdown) {
    context
        .computed
        .insert(crate::metrics::MetricId::ThetaCarry, breakdown.carry);
    context
        .computed
        .insert(crate::metrics::MetricId::ThetaRollDown, breakdown.roll_down);
    // Stamp the realized horizon so consumers rescaling these period totals
    // (e.g. P&L attribution) can normalize instead of assuming 1 day.
    context.computed.insert(
        crate::metrics::MetricId::ThetaPeriodDays,
        breakdown.horizon_days,
    );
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
        store_theta_breakdown(context, breakdown);
        Ok(breakdown.total)
    }
}

// Unit tests (internal helpers)

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::dates::{DayCount, DayCountContextState, VolatilityClock};
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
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
    fn calculate_theta_date_with_expiry_cap() {
        let base = test_date();
        let expiry = Date::from_calendar_date(2025, Month::January, 5).expect("expiry date");

        let rolled = calculate_theta_date(base, tenor("1W"), Some(expiry)).expect("roll 1W");
        assert_eq!(rolled, expiry);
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

        let rolled = calculate_theta_date(base, tenor("1D"), Some(expiry)).expect("roll 1D");
        assert_eq!(rolled, expiry);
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
    fn theta_workflow_short_dated_expiry_capped() {
        let base = test_date();
        let expiry = Date::from_calendar_date(2025, Month::January, 6).expect("expiry date");

        let theta_date_1d = calculate_theta_date(base, tenor("1D"), Some(expiry)).expect("roll 1D");
        assert_eq!(
            theta_date_1d,
            Date::from_calendar_date(2025, Month::January, 2).expect("expected date")
        );

        let theta_date_1w = calculate_theta_date(base, tenor("1W"), Some(expiry)).expect("roll 1W");
        assert_eq!(theta_date_1w, expiry);
    }

    #[test]
    fn theta_roll_rebases_term_surface_and_drops_expired_pillars() {
        let as_of = date!(2026 - 04 - 30);
        let rolled_date = date!(2026 - 05 - 01);
        let clock = VolatilityClock::new(as_of, DayCount::Act365F, DayCountContextState::default())
            .expect("valid opening clock");
        let next_clock = VolatilityClock::new(
            rolled_date,
            DayCount::Act365F,
            DayCountContextState::default(),
        )
        .expect("valid rolled clock");
        let surface = VolSurface::builder("EQ-VOL")
            .expiries(&[0.0027397260273972603, 0.2493150684931507, 0.25, 1.0])
            .secondary_values(&[90.0, 100.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.1, 0.11])
            .row(&[0.2, 0.21])
            .row(&[0.25, 0.26])
            .row(&[0.3, 0.31])
            .expiry_clock(clock.clone())
            .build()
            .expect("valid opening surface");

        let rolled = roll_vol_surface(&surface, &clock, next_clock, rolled_date)
            .expect("future expiries remain available");

        assert_eq!(
            rolled.expiries().len(),
            3,
            "the opening-day expiry should be removed"
        );
        assert!((rolled.expiries()[0] - 0.2465753424657534).abs() <= 1e-15);
        assert_eq!(rolled.expiries()[1], 0.25);
        assert!((rolled.expiries()[2] - 0.9972602739726028).abs() <= 1e-15);
        assert_eq!(rolled.vols(), &[0.2, 0.21, 0.25, 0.26, 0.3, 0.31]);
        assert_eq!(
            rolled
                .expiry_clock()
                .expect("rolled surface clock")
                .get_reference_date(),
            rolled_date
        );
    }
}
