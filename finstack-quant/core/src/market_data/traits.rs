//! Minimal traits for market data polymorphism.
//!
//! Defines lightweight trait interfaces for discount curves, forward curves,
//! and survival curves. These traits enable polymorphic pricing code while
//! keeping most functionality as concrete methods for better discoverability.
//!
//! # Design Philosophy
//!
//! - **Minimal trait surface**: Only methods needed for polymorphism
//! - **Concrete types preferred**: Most methods live on concrete curve types
//! - **Zero-cost abstraction**: Trait objects use dynamic dispatch only when needed

use crate::dates::{Date, DayCount, DayCountContext};
use crate::math::interp::exact_f64_eq;

// Minimal traits for polymorphism only

/// Minimal trait for discount curve polymorphism.
///
/// Only implement this where you need to accept different discount curve types.
/// Most code should use concrete curve types directly for better discoverability.
///
/// # Required Methods
///
/// - [`id`](Self::id) - Unique curve identifier
/// - [`base_date`](Self::base_date) - Valuation anchor date
/// - [`df`](Self::df) - Discount factor at source-clock time `t`
/// - [`instantaneous_forward`](Self::instantaneous_forward) - Analytic `-D'(t) / D(t)`
///
/// # Provided Methods
///
/// - [`day_count`](Self::day_count) - Day count convention (default: Act365F)
/// - [`day_count_context`](Self::day_count_context) - Day-count context
/// - [`df_on_date`](Self::df_on_date) - Discount factor on a calendar date
/// - [`df_between_dates`](Self::df_between_dates) - Relative discount factor between dates
/// - [`df_between_times`](Self::df_between_times) - Relative discount factor between times
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::dates::DayCount;
/// use finstack_quant_core::market_data::{term_structures::DiscountCurve,traits::Discounting};
/// use time::macros::date;
///
/// let curve = DiscountCurve::flat("USD",date!(2025 - 01 - 01),0.03,DayCount::Act365F)?;
/// let discounting: &dyn Discounting = &curve;
/// // One year at 3% continuously compounded, to within rounding.
/// assert!((discounting.df(1.0)? - 0.9704455335485082).abs() < 1e-14);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub trait Discounting: Send + Sync {
    /// Unique identifier of the curve.
    fn id(&self) -> &crate::types::CurveId;

    /// Exact immutable source identity for models reusing fitted curve state.
    ///
    /// The bytes must distinguish curve implementations, clocks, interpolation,
    /// tail policies, adjustments and all source data, including points beyond
    /// the fitted horizon. They are compared within this process only.
    /// A curve without a reproducible snapshot cannot support such reuse.
    fn source_snapshot(&self) -> crate::Result<std::sync::Arc<[u8]>> {
        Err(crate::Error::Validation(format!(
            "discount curve {} has no immutable source snapshot",
            self.id()
        )))
    }

    /// Base (valuation) date of the curve.
    fn base_date(&self) -> Date;

    /// Interior interpolation boundaries in curve time for discount-sensitive integration.
    /// Analytic curves have no nodal boundaries.
    fn knot_times(&self) -> &[f64] {
        &[]
    }

    /// Original source date on whose day-count axis numeric discount queries advance.
    /// Dated conditioning changes the displayed base date while retaining this clock.
    fn source_base_date(&self) -> Date {
        self.base_date()
    }

    /// Discount factor at time `t` (year fraction from [`base_date`](Self::base_date)).
    ///
    /// # Arguments
    ///
    /// * `t` - Finite curve time coordinate in years.
    ///
    /// # Errors
    ///
    /// Returns an error if `t` is non-finite, outside the curve's domain or
    /// tail policy, or evaluates to a non-finite or non-positive factor.
    fn df(&self, t: f64) -> crate::Result<f64>;

    /// Day count convention used by the curve for time-to-maturity calculations.
    ///
    /// **Important**: For consistent pricing, code that discounts cashflows should
    /// use the curve's day count (via this method) rather than the instrument's
    /// accrual day count.
    fn day_count(&self) -> DayCount {
        DayCount::Act365F
    }

    /// Day-count context of the curve's own time axis.
    ///
    /// Supplies the holiday calendar a business-day day count (Bus/252) needs
    /// to map dates to curve time. The context belongs to the curve, never to
    /// the instrument being discounted. Defaults to no calendar and no coupon
    /// metadata.
    fn day_count_context(&self) -> DayCountContext<'_> {
        DayCountContext::default()
    }

    /// Signed elapsed years on the source axis of a relative discount factor.
    ///
    /// Measuring both endpoints from the original source preserves nonadditive
    /// day counts after conditioning and uses the curve's own calendar.
    ///
    /// # Arguments
    ///
    /// * `from` - Settlement or valuation date anchoring the relative factor.
    /// * `to` - Payment date, possibly on the same source-time plateau.
    ///
    /// # Errors
    ///
    /// Propagates failures mapping either endpoint with the curve's day count.
    fn time_between_dates(&self, from: Date, to: Date) -> crate::Result<f64> {
        let coordinate = |date| {
            self.day_count().signed_year_fraction(
                self.source_base_date(),
                date,
                self.day_count_context(),
            )
        };
        Ok(coordinate(to)? - coordinate(from)?)
    }

    /// Discount factor on a specific calendar date using the curve's clock.
    ///
    /// Conditioned views override this method to map `date` on their retained
    /// original source clock.
    ///
    /// # Arguments
    ///
    /// * `date` - Target calendar date evaluated under the curve's day-count and
    ///   context.
    ///
    /// # Errors
    ///
    /// Returns an error if day-count calculation fails or the factor at the
    /// mapped coordinate cannot be admitted.
    fn df_on_date(&self, date: Date) -> crate::Result<f64> {
        let t = self.day_count().signed_year_fraction(
            self.base_date(),
            date,
            self.day_count_context(),
        )?;
        self.df(t)
    }

    /// Discount factor from `from` to `to` using the curve's day-count.
    ///
    /// Evaluates and admits both endpoint discount factors before checking the
    /// equal-date identity, returning `DF(0->to) / DF(0->from)`.
    ///
    /// # Arguments
    ///
    /// * `from` - Start date of the relative discounting interval.
    /// * `to` - End date of the interval; an earlier date inverts the ratio.
    ///
    /// # Errors
    ///
    /// Returns an error if day-count calculation fails, either endpoint factor
    /// cannot be admitted, or their quotient overflows or underflows to zero.
    #[inline]
    fn df_between_dates(&self, from: Date, to: Date) -> crate::Result<f64> {
        let df_from = self.df_on_date(from)?;
        if !df_from.is_finite() || df_from <= 0.0 {
            return Err(crate::Error::Validation(format!(
                "Invalid discount factor on 'from' date ({from}): {df_from}"
            )));
        }

        let df_to = self.df_on_date(to)?;
        if !df_to.is_finite() || df_to <= 0.0 {
            return Err(crate::Error::Validation(format!(
                "Invalid discount factor on 'to' date ({to}): {df_to}"
            )));
        }

        if from == to {
            return Ok(1.0);
        }

        let relative_df = df_to / df_from;
        if !relative_df.is_finite() || relative_df <= 0.0 {
            return Err(crate::Error::Validation(format!(
                "Invalid relative discount factor from {from} to {to}: {relative_df}"
            )));
        }
        Ok(relative_df)
    }

    /// Discount factor from `from_t` to `to_t` where `t` is year-fraction
    /// from [`base_date`](Self::base_date).
    ///
    /// Evaluates and admits both endpoint discount factors before checking the
    /// equal-coordinate identity, returning `DF(to_t) / DF(from_t)`.
    ///
    /// # Arguments
    ///
    /// * `from_t` - Finite start year fraction from [`base_date`](Self::base_date).
    /// * `to_t` - Finite end year fraction from [`base_date`](Self::base_date).
    ///
    /// # Errors
    ///
    /// Returns an error if either time is non-finite, either discount factor
    /// cannot be admitted, or their quotient overflows or underflows to zero.
    #[inline]
    fn df_between_times(&self, from_t: f64, to_t: f64) -> crate::Result<f64> {
        if !from_t.is_finite() || !to_t.is_finite() {
            return Err(crate::Error::Validation(format!(
                "df_between_times requires finite times, got from_t={from_t}, to_t={to_t}"
            )));
        }

        let df_from = self.df(from_t)?;
        if !df_from.is_finite() || df_from <= 0.0 {
            return Err(crate::Error::Validation(format!(
                "Invalid discount factor at 'from_t' ({from_t}): {df_from}"
            )));
        }

        let df_to = self.df(to_t)?;
        if !df_to.is_finite() || df_to <= 0.0 {
            return Err(crate::Error::Validation(format!(
                "Invalid discount factor at 'to_t' ({to_t}): {df_to}"
            )));
        }

        if exact_f64_eq(from_t, to_t) {
            return Ok(1.0);
        }

        let relative_df = df_to / df_from;
        if !relative_df.is_finite() || relative_df <= 0.0 {
            return Err(crate::Error::Validation(format!(
                "Invalid relative discount factor from {from_t} to {to_t}: {relative_df}"
            )));
        }
        Ok(relative_df)
    }

    /// Analytic instantaneous forward rate `-D'(t) / D(t)` at time `t`.
    ///
    /// Uses the derivative of the curve's actual evaluator with one-sided
    /// limits at knots and adjustment breakpoints (inward right at the source
    /// origin, left interval at interior breakpoints, inward left at the last
    /// pillar).
    ///
    /// # Arguments
    ///
    /// * `t` - Finite curve time coordinate in years.
    ///
    /// # Errors
    ///
    /// Returns an error if `t` is non-finite, outside the curve's domain or
    /// tail policy, or the derivative or factor quotient is invalid.
    fn instantaneous_forward(&self, t: f64) -> crate::Result<f64>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::market_data::term_structures::{DiscountCurve, NelsonSiegelModel, ParametricCurve};
    use crate::math::interp::{ExtrapolationPolicy, InterpStyle};
    use time::macros::date;

    const BASE: Date = date!(2025 - 01 - 01);

    #[test]
    fn compounding_time_retains_source_clock_after_conditioning() {
        // 30/360 from Jan 1 to Jan 30 and Jan 31 gives 29 and 30 days.
        // Re-anchoring at Jan 30 instead maps Jan 31 onto the same day.
        let settlement = date!(2025 - 01 - 30);
        let curve = DiscountCurve::flat("USD", BASE, 0.04, DayCount::Thirty360)
            .expect("curve")
            .condition(settlement)
            .expect("condition");
        let time = curve
            .time_between_dates(settlement, date!(2025 - 01 - 31))
            .expect("elapsed");
        assert!((time - 0.002777777777777778).abs() < 2e-17);
    }

    #[test]
    fn discounting_trait_prices_flat_curve() {
        let curve =
            DiscountCurve::flat("TEST", BASE, 0.03, DayCount::Act365F).expect("valid curve");
        let c: &dyn Discounting = &curve;
        // One ACT/365F year, continuous discounting. Allow binary64 interpolation rounding.
        assert!((c.df(1.0).expect("factor") - 0.9704455335485082).abs() < 1e-14);
    }

    #[test]
    fn discounting_df_between_dates_constant_curve_is_one() {
        let curve = ParametricCurve::builder("CONSTANT")
            .base_date(BASE)
            .day_count(DayCount::Act365F)
            .model(NelsonSiegelModel::ns(0., 0., 0., 1.).expect("zero yield"))
            .build()
            .expect("curve");
        let c: &dyn Discounting = &curve;
        assert_eq!(
            c.df_between_dates(BASE, date!(2026 - 01 - 01))
                .expect("zero carry"),
            1.0
        );
    }

    #[test]
    fn relative_discounting_rejects_overflow_and_underflow() {
        let curve = DiscountCurve::builder("EXTREME")
            .base_date(BASE)
            .day_count(DayCount::Act365F)
            .knots([(0., 1.), (1., 1e200), (2., 1e-200)])
            .interp(InterpStyle::Linear)
            .extrapolation(ExtrapolationPolicy::Error)
            .build()
            .expect("finite factors");
        let c: &dyn Discounting = &curve;
        let first = date!(2026 - 01 - 01);
        let second = date!(2027 - 01 - 01);
        assert_eq!(c.df_on_date(first).expect("positive"), 1e200);
        assert_eq!(c.df_on_date(second).expect("positive"), 1e-200);
        for (a, b) in [(first, second), (second, first)] {
            let err = c
                .df_between_dates(a, b)
                .expect_err("unrepresentable factor ratio");
            assert!(
                err.to_string().contains("Invalid relative discount factor"),
                "{err}"
            );
        }
        for (a, b) in [(1., 2.), (2., 1.)] {
            let err = c
                .df_between_times(a, b)
                .expect_err("unrepresentable factor ratio");
            assert!(
                err.to_string().contains("Invalid relative discount factor"),
                "{err}"
            );
        }
    }

    #[test]
    fn discounting_df_between_times_validates_denominator() {
        let curve = DiscountCurve::builder("BOUNDED")
            .base_date(BASE)
            .day_count(DayCount::Act365F)
            .knots([(0., 1.), (1., 0.9)])
            .interp(InterpStyle::Linear)
            .extrapolation(ExtrapolationPolicy::Error)
            .build()
            .expect("finite factors");
        // The unavailable denominator must fail even for an equal-time query.
        assert!(curve.df_between_times(2., 1.).is_err());
        assert!(curve.df_between_times(2., 2.).is_err());
        assert!(
            DiscountCurve::builder("ZERO")
                .base_date(BASE)
                .day_count(DayCount::Act365F)
                .knots([(0., 1.), (1., 0.)])
                .interp(InterpStyle::Linear)
                .extrapolation(ExtrapolationPolicy::Error)
                .build()
                .is_err()
        );
    }

    #[test]
    fn instantaneous_forward_matches_analytic_value() {
        let curve = ParametricCurve::builder("TERM")
            .base_date(BASE)
            .day_count(DayCount::Act365F)
            .model(NelsonSiegelModel::ns(0.04, -0.02, 0.015, 2.).expect("model"))
            .build()
            .expect("curve");
        let c: &dyn Discounting = &curve;
        // Nelson–Siegel forward at one decay time, rounded to binary64.
        assert!(
            (c.instantaneous_forward(2.).expect("forward") - 0.03816060279414279).abs() < 1e-12
        );
    }

    #[test]
    fn df_between_times_and_instantaneous_forward_reject_non_finite_times() {
        let curve =
            DiscountCurve::flat("TEST", BASE, 0.03, DayCount::Act365F).expect("valid curve");
        let c: &dyn Discounting = &curve;
        for (a, b) in [
            (f64::INFINITY, f64::INFINITY),
            (f64::NAN, 1.),
            (0., f64::NAN),
        ] {
            assert!(matches!(
                c.df_between_times(a, b),
                Err(crate::Error::Validation(_))
            ));
        }
        assert!(c.instantaneous_forward(f64::NAN).is_err());
        assert!(c.instantaneous_forward(f64::INFINITY).is_err());
    }
}
