//! Discount-factor conversion and cashflow-schedule present-value helpers.

use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;

/// Convert a discount factor to an effective continuously-compounded zero rate.
///
/// Delegates to [`finstack_quant_core::math::Compounding::Continuous::rate_from_df`],
/// returning finite `r` such that `exp(-r * t) = df`.
///
/// # Arguments
///
/// * `df` - Finite positive unitless discount factor.
/// * `t` - Strictly positive finite year fraction on the discount curve's clock.
/// * `context` - Pricing operation reported in input validation errors.
///
/// # Errors
///
/// Returns a `Validation` error when `df` is non-finite or non-positive or when
/// `t` is non-finite or `<= 0.0`, and a `Computation` error when the inverse
/// rate overflows (e.g. subnormal `df`) or underflows to zero for non-unit `df`.
#[inline]
pub fn zero_rate_from_df(df: f64, t: f64, context: &str) -> finstack_quant_core::Result<f64> {
    if !df.is_finite() || df <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{context}: discount factor must be finite and > 0, got {df:.6e} for t={t:.6}"
        )));
    }
    if !t.is_finite() || t <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{context}: discount time must be finite and > 0, got {t}"
        )));
    }
    finstack_quant_core::math::Compounding::Continuous
        .rate_from_df(df, t)
        .map_err(|err| match err {
            finstack_quant_core::Error::Computation(msg) => {
                finstack_quant_core::Error::Computation(format!("{context}: {msg}"))
            }
            finstack_quant_core::Error::Validation(msg) => {
                finstack_quant_core::Error::Validation(format!("{context}: {msg}"))
            }
            other => other,
        })
}

/// Schedule -> PV helper that uses the curve's own day count convention.
///
/// This variant ensures consistency between:
/// - Metric calculations (e.g., par rate using `df_on_date`)
/// - NPV calculations
///
/// Routes through `core::cashflow::npv` (record CORE-CONVENTIONS-016):
/// flows before `as_of` are excluded and a flow dated `as_of` counts at
/// factor 1 exactly when `include_today` is true.
/// An empty remaining schedule returns zero in the instrument's notional
/// currency; an instrument without a defined notional still returns an error.
///
/// # Arguments
///
/// * `instrument` - Cashflow-providing instrument whose remaining schedule is discounted.
/// * `market` - Market context supplying the discount curve and any curves needed to build cashflows.
/// * `as_of` - Valuation anchor date; cashflows strictly before `as_of` are excluded and flows on `as_of` are governed by `include_today`.
/// * `discount_curve_id` - Identifier of the discount curve whose own day-count axis discounts the flows.
/// * `include_today` - Whether cash dated `as_of` is still owed; chosen by the
///   product, with no default.
pub fn schedule_pv<S>(
    instrument: &S,
    market: &MarketContext,
    as_of: Date,
    discount_curve_id: &finstack_quant_core::types::CurveId,
    include_today: bool,
) -> finstack_quant_core::Result<Money>
where
    S: finstack_quant_cashflows::CashflowProvider,
{
    use finstack_quant_core::cashflow::npv;

    let flows = S::get_settlements(instrument, market, as_of, as_of, include_today)?;
    if flows.is_empty() {
        let notional = instrument
            .notional()?
            .ok_or(finstack_quant_core::InputError::TooFewPoints)?;
        return Ok(Money::from((0_i64, notional.currency())));
    }
    let disc = market.get_discounting(discount_curve_id.as_str())?;
    // Discount on the curve's own time axis, consistent with curve metrics.
    npv(disc.as_ref(), as_of, &flows, include_today)
}

/// Schedule → PV helper that uses the curve's own day count convention (raw `f64`).
///
/// Returns unrounded NPV for high-precision calibration and risk.
/// Empty remaining schedules return zero only when the instrument defines a
/// notional, matching the known-currency boundary of [`schedule_pv`].
///
/// # Arguments
///
/// * `instrument` - The instrument providing cashflows.
/// * `market` - Market data context.
/// * `as_of` - Valuation date used as the cashflow cutoff and the discounting
///   anchor on the resolved discount curve.
/// * `discount_curve_id` - ID of the discount curve to use.
/// * `include_today` - Whether cash dated `as_of` is still owed; chosen by the
///   product, with no default.
pub fn schedule_pv_raw<S>(
    instrument: &S,
    market: &MarketContext,
    as_of: Date,
    discount_curve_id: &finstack_quant_core::types::CurveId,
    include_today: bool,
) -> finstack_quant_core::Result<f64>
where
    S: finstack_quant_cashflows::CashflowProvider,
{
    use finstack_quant_core::cashflow::npv_amounts;

    let flows = S::get_settlements(instrument, market, as_of, as_of, include_today)?;
    if flows.is_empty() {
        instrument
            .notional()?
            .ok_or(finstack_quant_core::InputError::TooFewPoints)?;
        return Ok(0.0);
    }
    let expected_currency = flows[0].1.currency();
    for &(_, amount) in &flows[1..] {
        if amount.currency() != expected_currency {
            return Err(finstack_quant_core::Error::CurrencyMismatch {
                expected: expected_currency,
                actual: amount.currency(),
            });
        }
    }
    let disc = market.get_discounting(discount_curve_id.as_str())?;

    let amounts = flows
        .into_iter()
        .map(|(date, amount)| (date, amount.amount()))
        .collect::<Vec<_>>();
    npv_amounts(disc.as_ref(), as_of, &amounts, include_today)
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_cashflows::CashflowScheduleSource;
    use finstack_quant_cashflows::builder::CashFlowSchedule;
    use finstack_quant_core::cashflow::CFKind;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::InterpStyle;
    use finstack_quant_core::types::CurveId;
    use time::macros::date;

    struct EmptyFlowProvider;

    crate::impl_empty_cashflow_provider!(
        EmptyFlowProvider,
        finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
    );

    struct SingleFlowProvider;

    impl CashflowScheduleSource for SingleFlowProvider {
        fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
            Ok(Some(Money::from((100_i64, Currency::USD))))
        }

        fn raw_cashflow_schedule(
            &self,
            _market: &MarketContext,
            as_of: Date,
        ) -> finstack_quant_core::Result<CashFlowSchedule> {
            let flow_date = as_of + time::Duration::days(180);
            finstack_quant_cashflows::schedule_from_dated_flows(
                vec![
                    (as_of, Money::from((1_000_i64, Currency::USD))),
                    (flow_date, Money::from((100_i64, Currency::USD))),
                ],
                CFKind::Fixed,
                None,
                finstack_quant_cashflows::builder::CashFlowMeta::new(
                    finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
                ),
            )
        }
    }

    struct EmptyNoNotionalProvider;

    impl CashflowScheduleSource for EmptyNoNotionalProvider {
        fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
            Ok(None)
        }

        fn raw_cashflow_schedule(
            &self,
            _market: &MarketContext,
            _as_of: Date,
        ) -> finstack_quant_core::Result<CashFlowSchedule> {
            finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
                Vec::new(),
                None,
                finstack_quant_cashflows::builder::CashFlowMeta::new(
                    finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
                ),
            )
        }
    }

    #[test]
    fn zero_rate_validates_inputs_and_rejects_nonpositive_time_and_overflow() {
        for df in [f64::NAN, 0.0, -0.5, f64::INFINITY] {
            assert!(zero_rate_from_df(df, 1.0, "test").is_err());
            assert!(zero_rate_from_df(df, 0.0, "test").is_err());
        }
        for time in [0.0, -1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(zero_rate_from_df(1.0, time, "test").is_err());
        }
        // D > 1 gives a valid negative continuous rate: -ln(1.01) / 0.25.
        let r_neg = zero_rate_from_df(1.01, 0.25, "test").expect("valid negative rate");
        assert!((r_neg - (-0.039_801_323_412_672_33)).abs() < 1e-14);
        // Subnormal df with tiny positive t overflows to +inf and must error.
        assert!(zero_rate_from_df(f64::MIN_POSITIVE * 0.5, 1e-308, "test").is_err());
    }

    #[test]
    fn schedule_pv_raw_rejects_multi_currency_flows() -> finstack_quant_core::Result<()> {
        struct MixedCurrencyProvider;

        impl CashflowScheduleSource for MixedCurrencyProvider {
            fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
                Ok(Some(Money::from((100_i64, Currency::USD))))
            }

            fn raw_cashflow_schedule(
                &self,
                _market: &MarketContext,
                as_of: Date,
            ) -> finstack_quant_core::Result<CashFlowSchedule> {
                let d1 = as_of + time::Duration::days(90);
                let d2 = as_of + time::Duration::days(180);
                finstack_quant_cashflows::schedule_from_dated_flows(
                    vec![
                        (d1, Money::from((50_i64, Currency::USD))),
                        (d2, Money::from((50_i64, Currency::EUR))),
                    ],
                    CFKind::Fixed,
                    None,
                    finstack_quant_cashflows::builder::CashFlowMeta::new(
                        finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
                    ),
                )
            }
        }

        let as_of = date!(2024 - 01 - 01);
        let market = MarketContext::new()
            .insert(
                DiscountCurve::builder("DISC")
                    .base_date(as_of)
                    .knots([(0.0, 1.0), (1.0, 0.95)])
                    .interp(InterpStyle::Linear)
                    .day_count(DayCount::Act365F)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()?,
            )
            .expect("insert market curve");

        let err = schedule_pv_raw(
            &MixedCurrencyProvider,
            &market,
            as_of,
            &CurveId::new("DISC"),
            false,
        )
        .expect_err("mixed currencies must fail");
        assert!(matches!(
            err,
            finstack_quant_core::Error::CurrencyMismatch {
                expected: Currency::USD,
                actual: Currency::EUR,
            }
        ));
        Ok(())
    }

    #[test]
    fn empty_schedule_without_known_currency_remains_an_error() {
        let empty = EmptyFlowProvider;
        let market = MarketContext::new();
        let curve_id = CurveId::new("DISC");
        let as_of = date!(2025 - 01 - 16);
        assert!(matches!(
            schedule_pv(&empty, &market, as_of, &curve_id, false),
            Err(finstack_quant_core::Error::Input(
                finstack_quant_core::InputError::TooFewPoints
            ))
        ));
    }

    #[test]
    fn schedule_pv_raw_excludes_as_of_cash() -> finstack_quant_core::Result<()> {
        let as_of = date!(2024 - 01 - 01);
        let market = MarketContext::new()
            .insert(
                DiscountCurve::builder("DISC")
                    .base_date(as_of)
                    .knots([(0.0, 1.0), (1.0, 0.95)])
                    .interp(InterpStyle::Linear)
                    .day_count(DayCount::Act365F)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()?,
            )
            .expect("insert market curve");

        let pv = schedule_pv_raw(
            &SingleFlowProvider,
            &market,
            as_of,
            &CurveId::new("DISC"),
            false,
        )?;

        assert!(pv > 0.0);
        assert!(pv < 100.0);
        Ok(())
    }

    #[test]
    fn schedule_pv_raw_rejects_empty_schedule_without_known_currency() {
        let market = MarketContext::new();
        let curve_id = CurveId::new("DISC");
        let as_of = date!(2025 - 01 - 16);
        assert!(matches!(
            schedule_pv_raw(&EmptyNoNotionalProvider, &market, as_of, &curve_id, false),
            Err(finstack_quant_core::Error::Input(
                finstack_quant_core::InputError::TooFewPoints
            ))
        ));
    }
}
