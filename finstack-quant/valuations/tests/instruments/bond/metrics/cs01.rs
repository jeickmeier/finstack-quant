//! CS01 calculator tests.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::metrics::MetricId;
use time::macros::date;

#[test]
fn test_cs01_negative_for_long_bond() {
    let as_of = date!(2025 - 01 - 01);
    let mut bond = {
    let __issue = as_of;
    let __maturity = date!(2030 - 01 - 01);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("CS1".into())
            .notional(Money::new(100.0, Currency::USD).expect("valid money fixture"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .unwrap();

    bond.credit_curve_id = Some(CurveId::new("USD-CREDIT"));

    let disc = finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (5.0, 0.80)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let source = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(disc)
        .expect("insert market curve");
    let hazard = crate::instruments::test_support::credit::calibrated_hazard_curve(
        &source,
        as_of,
        "USD-CREDIT",
        "USD-CREDIT-ENTITY",
        "USD-OIS",
    )
    .unwrap();
    let market = source.insert(hazard).expect("insert market curve");

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Cs01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .unwrap();
    let cs01 = *result.get_measures().get("cs01").unwrap();
    assert!(
        cs01 < 0.0,
        "Long bond CS01 should be negative (wider spreads reduce PV), got {}",
        cs01
    );
    assert!(
        cs01.abs() < 1.0,
        "Bond CS01 should be small for $100 notional, got {}",
        cs01.abs()
    );
}

/// Item 1 regression: the CS01 z-spread fallback (used when a bond has **no**
/// credit curve) must reprice on the same settlement-anchored discounting basis
/// the Z-spread was calibrated on.
///
/// `ZSpreadCalculator` solves the spread with time/discount-factors measured
/// from the bond's settlement (`quote_date`) and a compounding-aware spread
/// shift. The CS01 fallback must use the *identical* basis; otherwise
/// `base_npv` is not the dirty price the spread was solved to and CS01 is
/// computed against the wrong curve. CS01 must therefore equal the
/// settlement-anchored finite difference
/// `price_from_z_spread(z + 1bp) - price_from_z_spread(z)`.
#[test]
fn test_cs01_zspread_fallback_uses_settlement_anchored_basis() {
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec;
    use finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides;

    let as_of = date!(2025 - 01 - 06);
    let notional = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    // `Bond::fixed` carries a 1-business-day settlement, so quote_date != as_of
    // and != the discount-curve base date.
    let mut bond = {
    let __issue = date!(2023 - 01 - 06);
    let __maturity = date!(2030 - 01 - 06);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("CS01-SETTLE".into())
            .notional(notional)
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .unwrap();
    bond.cashflow_spec =
        CashflowSpec::fixed(0.05, Tenor::annual(), DayCount::Act365F).expect("finite test coupon");
    bond.quote_compounding =
        finstack_quant_core::math::Compounding::Periodic(std::num::NonZeroU32::MIN);
    // No credit curve => CS01 takes the z-spread fallback.
    bond.credit_curve_id = None;
    // Quote off-par so the Z-spread (and hence CS01) is non-trivial.
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(96.5);

    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (7.0, 0.80)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ZSpread, MetricId::Cs01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .unwrap();
    let z = *result
        .get_measures()
        .get("z_spread")
        .expect("z_spread measure");
    let cs01 = *result.get_measures().get("cs01").expect("cs01 measure");

    // Offline annual-rate solve for the 96.5 clean quote and Jan 7
    // settlement. ACT/365F coupon dates Jan 6, 2026–2030, with the final
    // two payments moved to Monday. One-sided change in USD per bp.
    assert!((z - 0.025_844_285_947_734_025).abs() < 1e-10, "z = {z}");
    assert!(
        (cs01 - (-413.816_386_772_319_7)).abs() < 0.10,
        "CS01 = {cs01}"
    );
    // Sanity: a long bond's CS01 is negative.
    assert!(cs01 < 0.0, "long-bond CS01 should be negative, got {cs01}");
}
