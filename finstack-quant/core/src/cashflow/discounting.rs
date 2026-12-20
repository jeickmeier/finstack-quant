//! Present value of dated cash using a discounting source (record
//! CORE-CONVENTIONS-016).
//!
//! Two explicit paths share one selection contract:
//!
//! - [`npv`] for homogeneous [`Money`] cash, with exact Decimal products and
//!   sums (record 012).
//! - [`npv_amounts`] for caller-unit `f64` cash, with checked binary64
//!   products and ordered compensated summation.
//!
//! ```text
//! PV = Σ C_i · D(as_of, t_i)
//! ```
//!
//! # Selection
//!
//! Both take the valuation date `as_of` and a required `include_today`:
//! payments dated before `as_of` are excluded, payments on `as_of` are
//! included at factor 1 exactly when `include_today` is true, and later
//! payments use the source's relative factor
//! [`Discounting::df_between_dates`]`(as_of, date)`. Whether same-day cash is
//! still owed is the product owner's decision; there is no default. Rows are
//! kept in input order and are not sorted, merged or netted.
//!
//! # Examples
//!
//! ```rust
//! use finstack_quant_core::cashflow::npv;
//! use finstack_quant_core::currency::Currency;
//! use finstack_quant_core::dates::Date;
//! use finstack_quant_core::market_data::term_structures::DiscountCurve;
//! use finstack_quant_core::money::Money;
//! use time::Month;
//!
//! let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("Valid date");
//! let curve = DiscountCurve::builder("USD-OIS")
//!     .base_date(base_date)
//!     .day_count(finstack_quant_core::dates::DayCount::Act365F)
//!     .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
//!     .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
//!     .knots([(0.0, 1.0), (1.0, 0.95), (5.0, 0.78)])
//!     .build()?;
//! let flows = vec![(
//!     Date::from_calendar_date(2026, Month::January, 1).expect("Valid date"),
//!     Money::from((100_i64, Currency::USD)),
//! )];
//! let pv = npv(&curve, base_date, &flows, false)?;
//! assert!((pv.amount() - 95.0).abs() < 1e-12);
//! # Ok::<(), finstack_quant_core::Error>(())
//! ```
//!
//! # References
//!
//! - Hull, J. C. (2018). *Options, Futures, and Other Derivatives* (10th ed.).
//!   Pearson. Chapters 4-7 (Interest Rates and Curve Construction). `docs/REFERENCES.md#hull-options-futures`
//! - Andersen, L., & Piterbarg, V. (2010). *Interest Rate Modeling* (3 vols).
//!   Atlantic Financial Press. Volume 1, Chapter 3. `docs/REFERENCES.md#andersen-piterbarg-interest-rate-modeling`

use crate::dates::Date;
#[cfg(test)]
use crate::dates::DayCount;
use crate::market_data::traits::Discounting;
use crate::math::summation::NeumaierAccumulator;
use crate::money::Money;

/// Discount factor for a flat, continuously compounded rate over `years`.
///
/// ```text
/// DF(t) = exp(-r * t)
/// ```
///
/// The rate is a continuously compounded annual decimal and `years` is an
/// already-computed year fraction on the caller's time basis; no date,
/// day-count or compounding conversion is applied.
///
/// # Arguments
///
/// * `rate` - Finite continuously compounded annual rate as a decimal
///   (0.05 = 5 %). May be negative, including below -1.
/// * `years` - Finite, non-negative year fraction to the payoff horizon.
///
/// # Returns
///
/// The factor: exactly 1 when either argument is zero, above 1 for a
/// negative rate. Positive subnormal factors are returned as they are.
///
/// # Errors
///
/// Returns [`Error::Validation`](crate::Error::Validation) when `rate` is not
/// finite, `years` is not finite or is negative, the exponent `-rate * years`
/// is not finite, or the factor overflows or underflows to zero.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::cashflow::flat_discount_factor;
///
/// assert_eq!(flat_discount_factor(0.0, 5.0)?, 1.0);
/// assert!(flat_discount_factor(0.05, 1.0)? < 1.0);
/// assert!(flat_discount_factor(-0.01, 1.0)? > 1.0);
/// assert!(flat_discount_factor(0.05, -1.0).is_err());
/// // exp(-800) underflows to zero: an error, not a zero factor.
/// assert!(flat_discount_factor(8.0, 100.0).is_err());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn flat_discount_factor(rate: f64, years: f64) -> crate::Result<f64> {
    if !rate.is_finite() {
        return Err(crate::Error::Validation(format!(
            "discount rate must be finite, got {rate}"
        )));
    }
    if !years.is_finite() || years < 0.0 {
        return Err(crate::Error::Validation(format!(
            "discount horizon must be finite and non-negative, got {years}"
        )));
    }
    if rate == 0.0 || years == 0.0 {
        return Ok(1.0);
    }
    let exponent = -rate * years;
    if !exponent.is_finite() {
        return Err(crate::Error::Validation(format!(
            "discount exponent is not finite for rate={rate}, years={years}"
        )));
    }
    let factor = crate::math::elementary::exp(exponent);
    if !factor.is_finite() {
        return Err(crate::Error::Validation(format!(
            "discount factor overflowed for rate={rate}, years={years}"
        )));
    }
    if factor == 0.0 {
        return Err(crate::Error::Validation(format!(
            "discount factor underflowed to zero for rate={rate}, years={years}"
        )));
    }
    Ok(factor)
}

/// Present value of dated `Money` cash on `disc`.
///
/// Every amount must share the first row's currency (checked on every row,
/// including excluded ones). Payments before `as_of` are excluded; payments on
/// `as_of` are added at their exact amount when `include_today` is true; later
/// nonzero payments are multiplied by [`Discounting::df_between_dates`]`(as_of, date)`
/// via direct `BigInt` single-round shortest-text scaling (record 012 #4/#7,
/// amended 2026-12-09) and added in input order with exact-or-error addition. When no nonzero cash is
/// selected the result is zero in the flows' currency and the source is not
/// queried.
///
/// # Arguments
///
/// * `disc` - Discounting source; its own date admission, clock and
///   interpolation define the relative factors.
/// * `as_of` - Valuation date that payments are discounted to.
/// * `flows` - Payment dates and signed settlement cash, in one currency.
/// * `include_today` - Whether a payment dated `as_of` is still owed and
///   counts at factor 1. Chosen by the product owner; there is no default.
///
/// # Returns
///
/// Present value in the flows' currency.
///
/// # Errors
///
/// Returns `InputError::TooFewPoints` for empty `flows` (no currency is
/// known), `Error::CurrencyMismatch` for mixed currencies, any source error
/// from `df_between_dates`, `Error::Validation` for a non-finite or
/// non-positive factor, and Money admission, product or addition errors
/// (record 012).
///
/// # Example
///
/// ```rust
/// use finstack_quant_core::cashflow::npv;
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_core::dates::{Date, DayCount};
/// use finstack_quant_core::market_data::term_structures::DiscountCurve;
/// use finstack_quant_core::money::Money;
/// use time::Month;
///
/// let base = Date::from_calendar_date(2025, Month::January, 1).expect("Valid date");
/// let curve = DiscountCurve::builder("USD-OIS")
///     .base_date(base)
///     .day_count(DayCount::Act360)
///     .knots([(0.0, 1.0), (1.0, 0.95)])
///     .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
///     .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
///     .build()?;
/// let today = (base, Money::from((7_i64, Currency::USD)));
/// let later = (
///     Date::from_calendar_date(2026, Month::January, 1).expect("Valid date"),
///     Money::from((100_i64, Currency::USD)),
/// );
/// let excluding = npv(&curve, base, &[today, later], false)?;
/// let including = npv(&curve, base, &[today, later], true)?;
/// assert_eq!(including.checked_sub(excluding)?, Money::from((7_i64, Currency::USD)));
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn npv<D: Discounting + ?Sized>(
    disc: &D,
    as_of: Date,
    flows: &[(Date, Money)],
    include_today: bool,
) -> crate::Result<Money> {
    use crate::money::rounding::{repr_add, repr_mul_f64};
    use rust_decimal::Decimal;

    let Some(&(_, first)) = flows.first() else {
        return Err(crate::InputError::TooFewPoints.into());
    };
    let ccy = first.currency();
    for (_, amount) in flows {
        if amount.currency() != ccy {
            return Err(crate::Error::CurrencyMismatch {
                expected: ccy,
                actual: amount.currency(),
            });
        }
    }
    let minor_scale = u32::from(ccy.decimals());
    let mut total = Decimal::ZERO;
    let mut last_future: Option<(Date, f64)> = None;
    for &(date, amount) in flows {
        let amt = amount.amount_decimal();
        let Some(factor) = selected_factor(
            disc,
            as_of,
            date,
            include_today,
            amt.is_zero(),
            &mut last_future,
        )?
        else {
            continue;
        };
        let present = match factor {
            Factor::Today => amt,
            Factor::Future(df) => repr_mul_f64(amt, df)?,
        };
        total = repr_add(total, present, minor_scale)?;
    }
    Ok(Money::from_decimal(total, ccy))
}

/// Present value of dated scalar cash on `disc`.
///
/// Every amount must be finite (checked on every row, including excluded
/// ones). Selection is as for [`npv`]. Each later nonzero amount is multiplied
/// by its positive relative factor in binary64; a non-finite product, or a
/// zero product of a nonzero amount, is an error. Products and same-day
/// amounts are accumulated in input order with the shared checked Neumaier
/// sum, and a zero result is unsigned.
///
/// # Arguments
///
/// * `disc` - Discounting source; its own date admission, clock and
///   interpolation define the relative factors.
/// * `as_of` - Valuation date that payments are discounted to.
/// * `flows` - Payment dates and signed amounts in the caller's units; empty
///   input returns `0.0`.
/// * `include_today` - Whether a payment dated `as_of` is still owed and
///   counts at factor 1. Chosen by the product owner; there is no default.
///
/// # Returns
///
/// Present value in the caller's amount units.
///
/// # Errors
///
/// Returns `Error::Validation` for a non-finite amount, factor, product or
/// running total, a non-positive factor or a nonzero amount whose product
/// rounds to zero, and any source error from `df_between_dates`.
///
/// # Example
///
/// ```rust
/// use finstack_quant_core::cashflow::npv_amounts;
/// use finstack_quant_core::dates::Date;
/// use finstack_quant_core::market_data::term_structures::DiscountCurve;
/// use time::Month;
///
/// let base = Date::from_calendar_date(2025, Month::January, 1).expect("Valid date");
/// let curve = DiscountCurve::builder("USD-OIS")
///     .base_date(base)
///     .knots([(0.0, 1.0), (1.0, 0.95)])
///     .day_count(finstack_quant_core::dates::DayCount::Act365F)
///     .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
///     .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
///     .build()?;
/// assert_eq!(npv_amounts(&curve, base, &[], false)?, 0.0);
/// assert_eq!(npv_amounts(&curve, base, &[(base, 5.0)], true)?, 5.0);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn npv_amounts<D: Discounting + ?Sized>(
    disc: &D,
    as_of: Date,
    flows: &[(Date, f64)],
    include_today: bool,
) -> crate::Result<f64> {
    if let Some((date, amount)) = flows.iter().find(|(_, amount)| !amount.is_finite()) {
        return Err(crate::Error::Validation(format!(
            "cashflow amount on {date} must be finite, got {amount}"
        )));
    }
    let mut total = NeumaierAccumulator::new();
    let mut last_future: Option<(Date, f64)> = None;
    for &(date, amount) in flows {
        let Some(factor) = selected_factor(
            disc,
            as_of,
            date,
            include_today,
            amount == 0.0,
            &mut last_future,
        )?
        else {
            continue;
        };
        let present = match factor {
            Factor::Today => amount,
            Factor::Future(df) => {
                let product = amount * df;
                if !product.is_finite() {
                    return Err(crate::Error::Validation(format!(
                        "discounted cashflow on {date} is not finite"
                    )));
                }
                if product == 0.0 {
                    return Err(crate::Error::Validation(format!(
                        "discounted cashflow on {date} underflowed to zero"
                    )));
                }
                product
            }
        };
        total.add(present)?;
    }
    let result = total.get_total()?;
    Ok(if result == 0.0 { 0.0 } else { result })
}

/// The factor a selected row is valued at.
enum Factor {
    /// Same-day cash at factor 1, without a source query.
    Today,
    /// Validated relative factor `D(as_of, date)`.
    Future(f64),
}

/// Select a row and resolve its factor (record 016 #2-#5): past and zero rows
/// and excluded same-day rows are skipped without querying `disc`.
#[inline]
fn selected_factor<D: Discounting + ?Sized>(
    disc: &D,
    as_of: Date,
    date: Date,
    include_today: bool,
    is_zero: bool,
    last_future: &mut Option<(Date, f64)>,
) -> crate::Result<Option<Factor>> {
    if date < as_of || is_zero {
        return Ok(None);
    }
    if date == as_of {
        return Ok(include_today.then_some(Factor::Today));
    }
    if let Some((cached_date, cached_df)) = *last_future
        && cached_date == date
    {
        return Ok(Some(Factor::Future(cached_df)));
    }
    let df = disc.df_between_dates(as_of, date)?;
    if !df.is_finite() || df <= 0.0 {
        return Err(crate::Error::Validation(format!(
            "npv: discount factor for cashflow date {date} is invalid: {df}"
        )));
    }
    *last_future = Some((date, df));
    Ok(Some(Factor::Future(df)))
}
#[cfg(test)]
mod hardening_tests {
    use super::*;
    use crate::currency::Currency;
    use crate::dates::create_date;
    use time::Month;

    /// `npv` must discount to the supplied valuation date even when it differs
    /// from the curve's own base date — using the relative discount factor
    /// `DF(curve_base→d) / DF(curve_base→base)` rather than the curve-base-
    /// anchored `df(year_fraction(base, d))`.
    ///
    /// A non-flat curve is required: a flat curve is translation-invariant and
    /// would hide the time-origin error.
    #[test]
    fn npv_discounts_to_valuation_date_when_base_differs_from_curve_base() {
        use crate::market_data::term_structures::DiscountCurve;

        let curve_base = create_date(2025, Month::January, 1).expect("date");
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(curve_base)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, 0.95), (2.0, 0.88)])
            .interp(crate::math::interp::InterpStyle::LogLinear)
            .extrapolation(crate::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");

        let val_date = create_date(2026, Month::January, 1).expect("date"); // 1y forward
        let flow_date = create_date(2027, Month::January, 1).expect("date"); // 2y forward
        let flows = vec![(flow_date, Money::from((1_000_000_i64, Currency::USD)))];

        // Valuation at the curve base: PV = CF · DF(0→2y) = CF · 0.88.
        let pv_at_curve_base = npv(&curve, curve_base, &flows, false).expect("npv");
        assert!((pv_at_curve_base.amount() - 880_000.0).abs() < 1.0);

        // Valuation one year forward must use the relative DF
        // DF(1y→2y) = df(2)/df(1) = 0.88/0.95, not df(year_fraction(val,flow)).
        let pv_forward = npv(&curve, val_date, &flows, false).expect("npv");
        let expected_forward = 926_315.789_473_684_2;
        assert!(
            (pv_forward.amount() - expected_forward).abs() < 1.0,
            "npv with base != curve base must use the relative DF: got {}, expected {}",
            pv_forward.amount(),
            expected_forward
        );
        // The pre-fix engine returned CF·df(1y) = 950_000; guard the regression.
        assert!(
            (pv_forward.amount() - 950_000.0).abs() > 1_000.0,
            "npv must not reuse the curve-base-anchored df lookup"
        );
    }
}

/// The one malformed discount source the unit tests of this file share.
#[cfg(test)]
mod malformed_source {
    use super::Discounting;
    use crate::dates::Date;
    use crate::types::CurveId;

    // The open Discounting input contract permits external providers.
    // These malformed records exercise the production endpoint checks in
    // df_between_dates and NPV. A DiscountCurve builder would reject them
    // before that code could run. Only the supplied records may be read.
    pub(super) struct MalformedFactors {
        pub(super) id: CurveId,
        pub(super) base: Date,
        pub(super) factors: [(f64, f64); 2],
    }

    impl Discounting for MalformedFactors {
        fn id(&self) -> &CurveId {
            &self.id
        }
        fn base_date(&self) -> Date {
            self.base
        }
        fn df(&self, t: f64) -> crate::Result<f64> {
            self.factors
                .iter()
                .find(|(time, _)| time.to_bits() == t.to_bits())
                .map(|(_, factor)| *factor)
                .ok_or_else(|| crate::Error::Internal(format!("unlisted factor at {t}")))
        }
        fn instantaneous_forward(&self, _t: f64) -> crate::Result<f64> {
            Err(crate::Error::Internal("unexpected forward query".into()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::malformed_source::MalformedFactors;
    use super::*;
    use crate::currency::Currency;
    use crate::dates::create_date;
    use crate::types::CurveId;
    use time::Month;

    // Fixed factors and PVs below use 60-digit Decimal discounting. The
    // comparisons allow binary64 conversion and interpolation error.
    fn annual_curve(
        id: &str,
        base: Date,
        rate: f64,
        day_count: DayCount,
    ) -> crate::market_data::term_structures::DiscountCurve {
        use crate::market_data::term_structures::DiscountCurve;
        use crate::math::interp::{ExtrapolationPolicy, InterpStyle};
        DiscountCurve::from_zero_rates(
            id,
            base,
            &[(1.0, rate)],
            crate::math::Compounding::Periodic(std::num::NonZeroU32::MIN),
            day_count,
            InterpStyle::LogLinear,
            ExtrapolationPolicy::Extend,
        )
        .expect("valid annual zero rate")
    }

    #[test]
    fn flat_discount_factor_matches_the_closed_form() {
        for (rate, years, expected) in [
            (0.05, 1.0, 0.951_229_424_500_714),
            (0.02, 7.5, 0.860_707_976_425_057_8),
            (-0.01, 3.0, 1.030_454_533_953_517),
            (0.1, 0.25, 0.975_309_912_028_332_6),
        ] {
            let factor = flat_discount_factor(rate, years).expect("valid inputs");
            assert_eq!(factor, expected, "rate={rate}, years={years}");
        }
    }

    #[test]
    fn flat_discount_factor_is_one_at_the_identity_points() {
        assert_eq!(flat_discount_factor(0.0, 5.0).expect("zero rate"), 1.0);
        assert_eq!(flat_discount_factor(0.05, 0.0).expect("zero horizon"), 1.0);
    }

    #[test]
    fn flat_discount_factor_accretes_under_a_negative_rate() {
        // Negative rates are a real market state, not an input error.
        assert!(flat_discount_factor(-0.005, 2.0).expect("negative rate") > 1.0);
    }

    #[test]
    fn flat_discount_factor_matches_each_interval_and_full_horizon() {
        // The two intervals and their full horizon share a 3% rate.
        for (years, expected) in [
            (1.5, 0.955_997_481_833_1),
            (2.5, 0.927_743_486_328_552_9),
            (4.0, 0.886_920_436_717_157_5),
        ] {
            let actual = flat_discount_factor(0.03, years).expect("valid horizon");
            assert!((actual - expected).abs() < 1e-15, "years={years}");
        }
    }

    #[test]
    fn flat_discount_factor_rejects_bad_inputs() {
        // A non-finite rate must be reported here, not surface later as a
        // non-finite price with no indication of which input caused it.
        assert!(flat_discount_factor(f64::NAN, 1.0).is_err());
        assert!(flat_discount_factor(f64::INFINITY, 1.0).is_err());
        assert!(flat_discount_factor(0.05, f64::NAN).is_err());
        // Negative time would silently accrete rather than discount.
        assert!(flat_discount_factor(0.05, -1.0).is_err());
    }

    #[test]
    fn flat_discount_factor_rejects_overflow_to_infinity() {
        // A large negative rate over a long horizon overflows; that is an
        // error rather than an infinite discount factor.
        assert!(flat_discount_factor(-1000.0, 1e6).is_err());
    }

    #[test]
    fn tuples_npv_sums_future_flows() {
        let base = create_date(2025, Month::January, 1).expect("valid date");
        let curve = crate::market_data::term_structures::DiscountCurve::flat(
            "USD-OIS",
            base,
            0.0,
            DayCount::Act365F,
        )
        .expect("zero curve");
        let pay = base + time::Duration::days(1);
        let flows = vec![
            (pay, Money::from((10_i64, crate::currency::Currency::USD))),
            (pay, Money::from((5_i64, crate::currency::Currency::USD))),
        ];
        let pv = npv(&curve, base, &flows, false).expect("NPV calculation should succeed in test");
        assert!((pv.amount() - 15.0).abs() < 1e-12);
    }

    #[test]
    fn npv_rejects_invalid_valuation_date_discount_factor() {
        let base = create_date(2025, Month::January, 1).unwrap();
        let curve = MalformedFactors {
            id: CurveId::new("BAD-DF"),
            base,
            factors: [(0., 0.), (1., 1.)],
        };
        let flows = vec![(
            create_date(2026, Month::January, 1).unwrap(),
            Money::from((10_i64, Currency::USD)),
        )];

        let err = npv(&curve, base, &flows, false).expect_err("df_base <= 0 should be rejected");

        assert!(
            err.to_string()
                .contains("Invalid discount factor on 'from' date"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn npv_rejects_invalid_cashflow_discount_factor() {
        let base = create_date(2025, Month::January, 1).unwrap();
        let curve = MalformedFactors {
            id: CurveId::new("BAD-FLOW-DF"),
            base,
            factors: [(0., 1.), (1., f64::NAN)],
        };
        let flows = vec![(
            create_date(2026, Month::January, 1).unwrap(),
            Money::from((10_i64, Currency::USD)),
        )];

        let err = npv(&curve, base, &flows, false)
            .expect_err("non-finite cashflow discount factor should be rejected");

        assert!(
            err.to_string()
                .contains("Invalid discount factor on 'to' date"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn bus252_discount_curve_requires_its_own_calendar() {
        let base = create_date(2025, Month::January, 6).expect("Valid test date");
        let err = crate::market_data::term_structures::DiscountCurve::builder("BRL-FLAT")
            .base_date(base)
            .day_count(DayCount::Bus252)
            .interp(crate::math::interp::InterpStyle::LogLinear)
            .extrapolation(crate::math::interp::ExtrapolationPolicy::Extend)
            .knots([(0.0, 1.0), (1.0, 0.9)])
            .build()
            .expect_err("Bus/252 time axis needs a calendar");
        assert!(err.to_string().contains("requires a holiday calendar"));
    }

    #[test]
    fn npv_counts_business_days_on_the_curve_calendar() {
        use crate::market_data::term_structures::DiscountCurve;
        use crate::math::interp::{ExtrapolationPolicy, InterpStyle};

        let base = create_date(2025, Month::January, 6).expect("Valid test date");
        let pay = create_date(2025, Month::January, 13).expect("Valid test date");
        let curve = DiscountCurve::builder("BRL-BUS252")
            .base_date(base)
            .day_count(DayCount::Bus252)
            .calendar_id("target2")
            .knots([(0.0, 1.0), (1.0, 0.904_837_418_035_959_6)])
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .expect("calendar-backed Bus/252 curve");
        let flows = vec![(pay, Money::from((100_i64, Currency::USD)))];

        let pv = npv(&curve, base, &flows, false).expect("calendar-backed NPV");
        // Five TARGET2 working days from 6 to 13 January.
        let independently_counted = 99.801_784_009_462_45;
        assert!((pv.amount() - independently_counted).abs() < 1e-12);
        assert_eq!(curve.calendar_id(), Some("target2"));
    }

    #[test]
    fn test_npv_simple_with_flat_curve() {
        let base = create_date(2024, Month::January, 1).expect("Valid test date");
        let flows = vec![
            (base, Money::from((-100000_i64, Currency::USD))),
            (
                create_date(2025, Month::January, 1).expect("Valid test date"),
                Money::from((110000_i64, Currency::USD)),
            ),
        ];
        let rate: f64 = 0.05;
        let day_count = DayCount::Act365F;

        let curve = annual_curve("NPV-TEST", base, rate, day_count);

        // The default npv excludes flows on or before the valuation date, so
        // the time-0 outlay (-100000 at base) is NOT part of the pricing PV.
        let pv = npv(&curve, base, &flows, false).expect("NPV calculation should succeed in test");
        // 366 days at a 5% annual zero rate.
        assert!((pv.amount() - 104_747.901_997_724_37).abs() < 1e-9);
    }
    #[test]
    fn test_npv_zero_discount() {
        let base = create_date(2024, Month::January, 1).expect("Valid test date");
        let flows = vec![
            (base, Money::from((-100_i64, Currency::USD))),
            (
                create_date(2025, Month::January, 1).expect("Valid test date"),
                Money::from((100_i64, Currency::USD)),
            ),
        ];
        let day_count = DayCount::Act365F;

        let curve = annual_curve("ZERO-RATE", base, 0.0, day_count);

        // Default pricing semantics exclude the base-date flow, so only the
        // +100 remains.
        let pv = npv(&curve, base, &flows, false).expect("NPV calculation should succeed in test");
        assert_eq!(pv.amount(), 100.0);
    }

    /// Pricing excludes flows on or before the valuation date.
    #[test]
    fn test_npv_excludes_past_flows_by_default() {
        let base = create_date(2025, Month::January, 1).expect("Valid test date");
        let past = create_date(2024, Month::July, 1).expect("Valid test date");
        let future = create_date(2025, Month::July, 1).expect("Valid test date");
        let flows = vec![
            (past, Money::from((-50_i64, Currency::USD))), // past relative to base
            (base, Money::from((-25_i64, Currency::USD))), // on the valuation date
            (future, Money::from((55_i64, Currency::USD))), // future relative to base
        ];
        let rate: f64 = 0.05;
        let day_count = DayCount::Act365F;

        let curve = annual_curve("TEST", base, rate, day_count);

        // Default: only the strictly-future +55 flow is priced.
        let pv = npv(&curve, base, &flows, false).expect("NPV calculation should succeed in test");
        let only_future =
            npv(&curve, base, &flows[2..], false).expect("future-only NPV should succeed in test");
        assert_eq!(pv.amount(), only_future.amount());
        assert!((pv.amount() - 53.685_267_233_087_2).abs() < 1e-12);
    }

    /// If every flow is on or before the valuation date, the default
    /// pricing NPV is zero in the flows' currency (nothing left to price).
    #[test]
    fn test_npv_all_past_flows_is_zero() {
        let base = create_date(2025, Month::January, 1).expect("Valid test date");
        let flows = vec![
            (
                create_date(2024, Month::July, 1).expect("Valid test date"),
                Money::from((100_i64, Currency::USD)),
            ),
            (base, Money::from((50_i64, Currency::USD))),
        ];
        let day_count = DayCount::Act365F;
        let curve = annual_curve("TEST", base, 0.05, day_count);

        let pv = npv(&curve, base, &flows, false).expect("NPV should succeed");
        assert_eq!(pv.amount(), 0.0);
        assert_eq!(pv.currency(), Currency::USD);
    }

    #[test]
    fn test_npv_errors_on_empty_flows_with_flat_curve() {
        let base = create_date(2025, Month::January, 1).expect("Valid date");
        let flows: Vec<(Date, Money)> = vec![];
        let day_count = DayCount::Act365F;

        let curve = annual_curve("TEST", base, 0.05, day_count);

        let err = npv(&curve, base, &flows, false).expect_err("Should fail with empty flows");
        assert!(matches!(
            err,
            crate::Error::Input(crate::InputError::TooFewPoints)
        ));
    }

    #[test]
    fn npv_precision_many_cashflows() {
        // 120 identical `Money` amounts at a unit discount factor. `npv` adds
        // them in Decimal, so the total is exact.
        let base = create_date(2025, Month::January, 1).expect("valid date");
        let curve = crate::market_data::term_structures::DiscountCurve::flat(
            "PRECISION-TEST",
            base,
            0.0,
            DayCount::Act365F,
        )
        .expect("zero curve");

        // Create 120 cashflows (30Y quarterly), each 100.0 USD
        // With DF=1.0 (flat curve), the sum should be exactly 12000.0
        let flows: Vec<(Date, Money)> = (91..=10_920)
            .step_by(91)
            .map(|days| {
                let date = base + time::Duration::days(days);
                (date, Money::from((100_i64, Currency::USD)))
            })
            .collect();

        let pv = npv(&curve, base, &flows, false).expect("NPV should succeed");

        // Decimal addition of these unit amounts is exact.
        assert!(
            (pv.amount() - 12000.0).abs() < 1e-10,
            "NPV precision lost with {} cashflows: expected 12000.0, got {} (error: {:.2e})",
            flows.len(),
            pv.amount(),
            (pv.amount() - 12000.0).abs()
        );
    }
}

#[cfg(test)]
mod record_016_tests {
    use super::malformed_source::MalformedFactors;
    use super::*;
    use crate::currency::Currency;
    use crate::market_data::term_structures::DiscountCurve;
    use time::Month;

    // A valid six-month curve with no admissible factor on any future
    // payment date in these selection tests.
    fn bounded_curve(as_of: Date) -> DiscountCurve {
        DiscountCurve::builder("BOUNDED")
            .base_date(as_of)
            .day_count(crate::dates::DayCount::Act365F)
            .knots([(0., 1.), (0.5, 0.98)])
            .interp(crate::math::interp::InterpStyle::LogLinear)
            .extrapolation(crate::math::interp::ExtrapolationPolicy::Error)
            .build()
            .expect("valid bounded curve")
    }

    fn day(y: i32, m: Month, d: u8) -> Date {
        crate::dates::create_date(y, m, d).expect("date")
    }

    fn usd(amount: i64) -> Money {
        Money::from((amount, Currency::USD))
    }

    #[test]
    fn same_day_cash_is_a_caller_choice() {
        let as_of = day(2025, Month::January, 2);
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(day(2025, Month::January, 1))
            .knots([(0.0, 1.0), (1.0, 0.95)])
            .day_count(crate::dates::DayCount::Act365F)
            .interp(crate::math::interp::InterpStyle::LogLinear)
            .extrapolation(crate::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        let flows = [(as_of, usd(7)), (day(2026, Month::January, 2), usd(100))];
        let excluded = npv(&curve, as_of, &flows, false).expect("exclude today");
        let included = npv(&curve, as_of, &flows, true).expect("include today");
        assert!((included.amount() - 102.0).abs() < 1e-12);
        assert!((excluded.amount() - 95.0).abs() < 1e-12);
        let scalar: Vec<_> = flows.iter().map(|(d, m)| (*d, m.amount())).collect();
        let s_excluded = npv_amounts(&curve, as_of, &scalar, false).expect("scalar");
        let s_included = npv_amounts(&curve, as_of, &scalar, true).expect("scalar");
        // One full year from the valuation date at a 0.95 annual factor.
        assert!((s_excluded - 95.0).abs() < 1e-12);
        assert!((s_included - 102.0).abs() < 1e-12);
    }

    #[test]
    fn skipped_flows_do_not_require_future_curve_coverage() {
        let as_of = day(2025, Month::January, 1);
        let curve = bounded_curve(as_of);
        let flows = [
            (day(2024, Month::June, 1), usd(5)),
            (as_of, usd(3)),
            (day(2026, Month::January, 1), usd(0)),
        ];
        assert_eq!(
            npv(&curve, as_of, &flows, false).expect("nothing selected"),
            Money::zero(Currency::USD)
        );
        assert_eq!(
            npv(&curve, as_of, &flows, true).expect("today only"),
            usd(3)
        );
        let scalar = [
            (day(2024, Month::June, 1), 5.0),
            (day(2026, Month::January, 1), 0.0),
        ];
        assert_eq!(
            npv_amounts(&curve, as_of, &scalar, false).expect("scalar"),
            0.0
        );
        assert_eq!(
            npv_amounts(&curve, as_of, &[], true).expect("empty scalar"),
            0.0
        );
        // A selected nonzero future flow still needs its factor.
        assert!(
            npv(
                &curve,
                as_of,
                &[(day(2026, Month::January, 1), usd(1))],
                false
            )
            .is_err()
        );
    }

    /// `Discounting` is an open trait, so a caller's source can return a
    /// factor no production curve holds. Every factor of this source is NaN,
    /// at the valuation date and at the payment date, and any other time is
    /// an error: a successful result proves the source was never queried.
    #[test]
    fn nothing_selected_returns_zero_without_querying_the_source() {
        let as_of = day(2025, Month::January, 1);
        let curve = MalformedFactors {
            id: crate::types::CurveId::new("UNUSABLE"),
            base: as_of,
            factors: [(0.0, f64::NAN), (1.0, f64::NAN)],
        };
        let flows = [
            (day(2024, Month::June, 1), usd(5)),
            (as_of, usd(3)),
            (day(2026, Month::January, 1), usd(0)),
        ];
        assert_eq!(
            npv(&curve, as_of, &flows, false).expect("nothing selected"),
            Money::zero(Currency::USD)
        );
        assert_eq!(
            npv(&curve, as_of, &flows, true).expect("today only"),
            usd(3)
        );
        let scalar = [
            (day(2024, Month::June, 1), 5.0),
            (day(2026, Month::January, 1), 0.0),
        ];
        assert_eq!(
            npv_amounts(&curve, as_of, &scalar, false).expect("scalar"),
            0.0
        );
        assert_eq!(
            npv_amounts(&curve, as_of, &[], true).expect("empty scalar"),
            0.0
        );
        // A selected nonzero future flow reads the source and is rejected
        // for its non-finite factor.
        let selected = day(2026, Month::January, 1);
        assert!(matches!(
            npv(&curve, as_of, &[(selected, usd(1))], false),
            Err(crate::Error::Validation(_))
        ));
        assert!(matches!(
            npv_amounts(&curve, as_of, &[(selected, 1.0)], false),
            Err(crate::Error::Validation(_))
        ));
    }

    #[test]
    fn every_row_is_validated_before_selection() {
        let as_of = day(2025, Month::January, 1);
        let curve = bounded_curve(as_of);
        // Empty Money supplies no currency.
        assert!(npv(&curve, as_of, &[], false).is_err());
        // A past row's currency still has to match.
        let mixed = [
            (
                day(2024, Month::June, 1),
                Money::from((5_i64, Currency::EUR)),
            ),
            (day(2024, Month::July, 1), usd(5)),
        ];
        assert!(matches!(
            npv(&curve, as_of, &mixed, false),
            Err(crate::Error::CurrencyMismatch { .. })
        ));
        // A discarded past scalar row must still be finite.
        assert!(
            npv_amounts(
                &curve,
                as_of,
                &[(day(2024, Month::June, 1), f64::NAN)],
                false
            )
            .is_err()
        );
    }

    #[test]
    fn scalar_products_that_underflow_are_errors() {
        let as_of = day(2025, Month::January, 1);
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (1.0, 0.5)])
            .day_count(crate::dates::DayCount::Act365F)
            .interp(crate::math::interp::InterpStyle::LogLinear)
            .extrapolation(crate::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        let tiny = [(day(2026, Month::January, 1), 5e-324)];
        assert!(npv_amounts(&curve, as_of, &tiny, false).is_err());
    }

    #[test]
    fn flat_factor_rejects_underflow_and_keeps_subnormals() {
        assert!(flat_discount_factor(8.0, 100.0).is_err());
        let subnormal = flat_discount_factor(1.0, 740.0).expect("positive subnormal factor");
        assert!(subnormal > 0.0 && subnormal < f64::MIN_POSITIVE);
        assert!(flat_discount_factor(-1.0, 800.0).is_err(), "overflow");
        assert_eq!(
            flat_discount_factor(f64::MAX, 0.0).expect("zero horizon"),
            1.0
        );
    }

    #[test]
    fn npv_is_monotone_across_deep_discount_factors_and_rejects_true_underflow() {
        let as_of = day(2025, Month::January, 1);
        let one_year = day(2026, Month::January, 1);

        // Monotone admissibility across rT in [0.0, 60.0] (including 28.0..30.0
        // where multi-digit f64 discount factors drop below ~4.19e-13).
        let mut prev_pv = f64::INFINITY;
        // Decimal 70-digit continuous discounting over one ACT/365F year.
        // Each pair gives the annual rate and the unrounded dollar value.
        for (rt, expected) in [
            (0.0, 1000000.0),
            (0.5, 606530.6597126335),
            (1.0, 367879.44117144233),
            (1.5, 223130.16014842983),
            (2.0, 135335.28323661268),
            (2.5, 82084.99862389879),
            (3.0, 49787.06836786394),
            (3.5, 30197.3834223185),
            (4.0, 18315.638888734182),
            (4.5, 11108.996538242307),
            (5.0, 6737.946999085467),
            (5.5, 4086.771438464067),
            (6.0, 2478.7521766663585),
            (6.5, 1503.4391929775725),
            (7.0, 911.8819655545162),
            (7.5, 553.0843701478336),
            (8.0, 335.4626279025118),
            (8.5, 203.46836901064418),
            (9.0, 123.40980408667954),
            (9.5, 74.85182988770059),
            (10.0, 45.39992976248485),
            (10.5, 27.53644934974716),
            (11.0, 16.70170079024566),
            (11.5, 10.13009359863071),
            (12.0, 6.14421235332821),
            (12.5, 3.726653172078671),
            (13.0, 2.2603294069810542),
            (13.5, 1.3709590863840844),
            (14.0, 0.8315287191035678),
            (14.5, 0.5043476625678881),
            (15.0, 0.3059023205018258),
            (15.5, 0.18553913626159782),
            (16.0, 0.11253517471925911),
            (16.5, 0.0682560337633487),
            (17.0, 0.041399377187851666),
            (17.5, 0.025109991557439818),
            (18.0, 0.015229979744712628),
            (18.5, 0.009237449661970595),
            (19.0, 0.005602796437537268),
            (19.5, 0.003398267819495071),
            (20.0, 0.0020611536224385578),
            (20.5, 0.0012501528663867425),
            (21.0, 0.0007582560427911906),
            (21.5, 0.00045990553786523166),
            (22.0, 0.00027894680928689246),
            (22.5, 0.00016918979226151305),
            (23.0, 0.0001026187963170189),
            (23.5, 6.224144622907783e-05),
            (24.0, 3.7751345442790975e-05),
            (24.5, 2.2897348456455528e-05),
            (25.0, 1.388794386496402e-05),
            (25.5, 8.423463754468647e-06),
            (26.0, 5.1090890280633245e-06),
            (26.5, 3.0988191387218254e-06),
            (27.0, 1.8795288165390832e-06),
            (27.5, 1.1399918530443554e-06),
            (28.0, 6.914400106940203e-07),
            (28.5, 4.1937956583795445e-07),
            (29.0, 2.5436656473769227e-07),
            (29.5, 1.542811203191888e-07),
            (30.0, 9.357622968840174e-08),
            (30.5, 5.675685232632723e-08),
            (31.0, 3.442477108469976e-08),
            (31.5, 2.0879679116459337e-08),
            (32.0, 1.2664165549094175e-08),
            (32.5, 7.681204685202095e-09),
            (33.0, 4.6588861451033975e-09),
            (33.5, 2.8257572871156114e-09),
            (34.0, 1.713908431542013e-09),
            (34.5, 1.039538011670222e-09),
            (35.0, 6.30511676014699e-10),
            (35.5, 3.8242466280971353e-10),
            (36.0, 2.3195228302435694e-10),
            (36.5, 1.4068617124461468e-10),
            (37.0, 8.533047625744066e-11),
            (37.5, 5.175555005801869e-11),
            (38.0, 3.1391327920480296e-11),
            (38.5, 1.9039802832864524e-11),
            (39.0, 1.1548224173015786e-11),
            (39.5, 7.0043520261686456e-12),
            (40.0, 4.248354255291589e-12),
            (40.5, 2.576757109154981e-12),
            (41.0, 1.5628821893349889e-12),
            (41.5, 9.479359653504757e-13),
            (42.0, 5.749522264293559e-13),
            (42.5, 3.4872615319944466e-13),
            (43.0, 2.1151310375910805e-13),
            (43.5, 1.2828918236087848e-13),
            (44.0, 7.781132241133796e-14),
            (44.5, 4.7194952715261234e-14),
            (45.0, 2.862518580549394e-14),
            (45.5, 1.7362052831002948e-14),
            (46.0, 1.0530617357553813e-14),
            (46.5, 6.387142293058423e-15),
            (47.0, 3.873997628687187e-15),
            (47.5, 2.3496983374528172e-15),
            (48.0, 1.4251640827409352e-15),
            (48.5, 8.644057113036095e-16),
            (49.0, 5.242885663363464e-16),
            (49.5, 3.1799709001977494e-16),
            (50.0, 1.9287498479639178e-16),
            (50.5, 1.1698459177061964e-16),
            (51.0, 7.095474162284704e-17),
            (51.5, 4.303622624624487e-17),
            (52.0, 2.610279069667705e-17),
            (52.5, 1.583214286159632e-17),
            (53.0, 9.602680054508676e-18),
            (53.5, 5.824319868470494e-18),
            (54.0, 3.532628572200807e-18),
            (54.5, 2.1426475384166536e-18),
            (55.0, 1.299581425007503e-18),
            (55.5, 7.882359790600851e-19),
            (56.0, 4.780892883885469e-19),
            (56.5, 2.899758114878488e-19),
            (57.0, 1.7587922024243116e-19),
            (57.5, 1.0667613948338532e-19),
            (58.0, 6.470234925645461e-20),
            (58.5, 3.9243958579474627e-20),
            (59.0, 2.3802664086944006e-20),
            (59.5, 1.4437045551572354e-20),
            (60.0, 8.75651076269652e-21),
        ] {
            let curve = DiscountCurve::flat("DEEP", as_of, rt, crate::dates::DayCount::Act365F)
                .expect("curve");
            let amount = Money::from((1_000_000_i64, Currency::USD));
            let pv_money = npv(&curve, as_of, &[(one_year, amount)], false)
                .expect("deep discount factor should succeed when product >= 0.5e-28");
            let pv_scalar =
                npv_amounts(&curve, as_of, &[(one_year, 1_000_000.0)], false).expect("scalar npv");
            // Exact half-quantum Decimal bound at scale 28 (<= 1e-14 relative
            // whenever PV >= 1e-13, and <= 0.5e-28 absolute all the way to rT = 60).
            let abs_err = (pv_money.amount() - pv_scalar).abs();
            let bound = 0.5e-28 + 1e-14 * expected;
            assert!((pv_scalar - expected).abs() <= bound, "scalar at {rt}");
            assert!(
                (pv_money.amount() - expected).abs() <= bound,
                "money at {rt}"
            );
            assert!(
                abs_err <= bound,
                "rT={rt}: money={} vs scalar={} (abs_err={abs_err:.2e}, bound={bound:.2e})",
                pv_money.amount(),
                pv_scalar
            );
            assert!(pv_money.amount() <= prev_pv, "non-monotone PV at rT={rt}");
            prev_pv = pv_money.amount();
        }

        // Large-unit currency (VND) discounted by exp(-30.0).
        let curve_30 = DiscountCurve::builder("VND-30")
            .base_date(as_of)
            .knots([(0.0, 1.0), (1.0, 9.357622968840175e-14)])
            .day_count(crate::dates::DayCount::Act365F)
            .interp(crate::math::interp::InterpStyle::LogLinear)
            .extrapolation(crate::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        let vnd = Money::from((25_000_000_000_000_i64, Currency::VND));
        let vnd_pv = npv(&curve_30, as_of, &[(one_year, vnd)], false).expect("VND PV succeeds");
        assert_eq!(
            vnd_pv.amount_decimal().normalize().to_string(),
            "2.33940574221004375"
        );

        // Genuinely underflowing nonzero product (< 0.5e-28) still fails with DecimalUnderflow.
        let curve_70 = DiscountCurve::builder("UNDERFLOW")
            .base_date(as_of)
            .knots([(0.0, 1.0), (1.0, 3.975449735908647e-31)])
            .day_count(crate::dates::DayCount::Act365F)
            .interp(crate::math::interp::InterpStyle::LogLinear)
            .extrapolation(crate::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        assert!(matches!(
            npv(&curve_70, as_of, &[(one_year, usd(1))], false),
            Err(crate::Error::Input(crate::InputError::DecimalUnderflow))
        ));
    }
}
