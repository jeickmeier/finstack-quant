//! Accrued interest calculator tests via the metrics framework.
//!
//! These tests validate accrued interest calculation through the `MetricId::Accrued`
//! interface. For direct tests of the underlying `accrual::accrued_interest()`
//! function (including Linear vs Compounded, ex-coupon, and amortizing scenarios),
//! see `../bond_accrued_interest.rs`.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::bond::Bond;
use time::macros::date;

fn create_curve(base_date: Date) -> MarketContext {
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots([(0.0, 1.0), (5.0, 0.80)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

#[test]
fn test_accrued_uses_settlement_at_issue() {
    let as_of = date!(2025 - 01 - 01);
    let bond = {
        let __issue = as_of;
        let __maturity = date!(2030 - 01 - 01);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.06).expect("valid rate fixture");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: finstack_quant_core::dates::StubKind::ShortFront,
                    grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                        && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                            == __maturity
                    {
                        finstack_quant_core::dates::GridMode::EndOfMonth
                    } else {
                        finstack_quant_core::dates::GridMode::Natural
                    },
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?;
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("ACCR1".into())
                .notional(Money::new(100.0, Currency::USD).expect("valid money fixture"))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .unwrap();
    let market = create_curve(as_of);
    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Accrued],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let accrued = *result.get_measures().get("accrued").unwrap();
    assert!((accrued - 0.016666666666666666).abs() < 1e-12);
}

#[test]
fn test_accrued_mid_period() {
    let issue = date!(2025 - 01 - 01);
    let mid = date!(2025 - 04 - 01); // ~3 months later
    let bond = {
        let __issue = issue;
        let __maturity = date!(2030 - 01 - 01);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.06).expect("valid rate fixture");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: finstack_quant_core::dates::StubKind::ShortFront,
                    grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                        && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                            == __maturity
                    {
                        finstack_quant_core::dates::GridMode::EndOfMonth
                    } else {
                        finstack_quant_core::dates::GridMode::Natural
                    },
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?;
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("ACCR2".into())
                .notional(Money::new(100.0, Currency::USD).expect("valid money fixture"))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .unwrap();
    let market = create_curve(mid);
    let result = bond
        .price_with_metrics(
            &market,
            mid,
            &[MetricId::Accrued],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let accrued = *result.get_measures().get("accrued").unwrap();
    assert!(accrued > 0.0 && accrued < 3.0); // Semi-annual 6% = 3% per period
}

#[test]
fn test_quoted_price_accrued_uses_settlement_date() {
    let issue = date!(2025 - 01 - 01);
    let as_of = date!(2025 - 04 - 01);
    let mut bond = {
        let __issue = issue;
        let __maturity = date!(2030 - 01 - 01);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.06).expect("valid rate fixture");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: finstack_quant_core::dates::StubKind::ShortFront,
                    grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                        && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                            == __maturity
                    {
                        finstack_quant_core::dates::GridMode::EndOfMonth
                    } else {
                        finstack_quant_core::dates::GridMode::Natural
                    },
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?;
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("ACCR-QUOTE".into())
                .notional(Money::new(1_000.0, Currency::USD).expect("valid money fixture"))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .unwrap();
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(98.5);

    let market = create_curve(as_of);
    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[
                MetricId::Accrued,
                MetricId::CleanPrice,
                MetricId::DirtyPrice,
            ],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let accrued = *result.get_measures().get("accrued").unwrap();
    let clean = *result.get_measures().get("clean_price").unwrap();
    let dirty = *result.get_measures().get("dirty_price").unwrap();

    // April 2 settlement includes 91 US 30/360 days at 6%.
    assert!((clean - 985.0).abs() < 1e-9);
    assert!((accrued - 15.166666666666666).abs() < 1e-9);
    assert!((dirty - 1000.1666666666666).abs() < 1e-9);
}

#[test]
fn test_accrued_frn_uses_published_reset() {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;

    let issue = date!(2025 - 01 - 01);
    let as_of = date!(2025 - 03 - 15); // mid-quarter

    // Build market with discount and forward curve
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(issue)
        .knots([(0.0, 1.0), (1.0, 0.99)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let fwd = ForwardCurve::flat("USD-SOFR-3M", issue, 0.05, DayCount::Act360).unwrap();
    let market = MarketContext::new()
        .insert_series(super::sofr_3m_fixing(date!(2025 - 01 - 02), 0.04))
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve");

    // Floating-rate bond with SOFR 3M (using new CashflowSpec)
    use finstack_quant_core::dates::Tenor;
    use finstack_quant_core::types::Attributes;
    use finstack_quant_core::types::CurveId;
    use finstack_quant_valuations_fixed_income::bond::CashflowSpec;
    let bond = Bond::builder()
        .id("FRN1".into())
        .notional(Money::new(100.0, Currency::USD).expect("valid money fixture"))
        .issue_date(issue)
        .maturity(date!(2026 - 01 - 01))
        .cashflow_spec({
            let mut spec = CashflowSpec::floating(
                CurveId::new("USD-SOFR-3M"),
                0.0,
                Tenor::quarterly(),
                DayCount::Act360,
                Some(0),
            )
            .expect("finite test rate");
            if let CashflowSpec::Floating(ref mut f) = spec {
                f.schedule
                    .update(|i| {
                        i.business_day_convention =
                            finstack_quant_core::dates::BusinessDayConvention::Unadjusted;
                    })
                    .expect("unadjusted");
            }
            spec
        })
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .credit_curve_id_opt(None)
        .attributes(Attributes::new())
        .settlement_convention(
            finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ..Default::default()
            },
        )
        .build()
        .unwrap();

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Accrued],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let accrued = *result.get_measures().get("accrued").unwrap();

    // USD 100 at 4% for 73 ACT/360 days.
    let expected = 0.8111111111111111;
    assert!(
        (accrued - expected).abs() < 1e-12,
        "{accrued} != {expected}"
    );
}

#[test]
fn test_clean_dirty_ex_coupon_parity() {
    // Clean = Dirty - Accrued; around ex-coupon date accrued should reset
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::money::Money;

    let issue = date!(2025 - 01 - 01);
    let as_of_before = date!(2025 - 06 - 28);
    let as_of_after = date!(2025 - 07 - 02);

    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(issue)
        .knots([(0.0, 1.0), (5.0, 0.9)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    let bond = {
        let __issue = issue;
        let __maturity = date!(2026 - 01 - 01);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.06).expect("valid rate fixture");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: finstack_quant_core::dates::StubKind::ShortFront,
                    grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                        && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                            == __maturity
                    {
                        finstack_quant_core::dates::GridMode::EndOfMonth
                    } else {
                        finstack_quant_core::dates::GridMode::Natural
                    },
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?;
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("B".into())
                .notional(Money::new(100.0, Currency::USD).expect("valid money fixture"))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .unwrap();

    // Before coupon date: accrued > 0
    let res_before = bond
        .price_with_metrics(
            &market,
            as_of_before,
            &[
                MetricId::Accrued,
                MetricId::DirtyPrice,
                MetricId::CleanPrice,
            ],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let acc_before = res_before.get_measures()["accrued"];
    let dirty_before = res_before.get_measures()["dirty_price"];
    let clean_before = res_before.get_measures()["clean_price"];
    // June 30 settlement. USD 3 due July 1 and USD 103 due January 2,
    // discounted at the continuous rate implied by DF(5Y)=0.90.
    assert!((acc_before - 2.9833333333333334).abs() < 1e-9);
    assert!((dirty_before - 104.89971830374309).abs() < 1e-6);
    assert!((clean_before - 101.91638497040975).abs() < 1e-6);

    // After coupon date: check parity and ensure accrued decreased
    let res_after = bond
        .price_with_metrics(
            &market,
            as_of_after,
            &[
                MetricId::Accrued,
                MetricId::DirtyPrice,
                MetricId::CleanPrice,
            ],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let acc_after = res_after.get_measures()["accrued"];
    let dirty_after = res_after.get_measures()["dirty_price"];
    let clean_after = res_after.get_measures()["clean_price"];
    // July 3 settlement includes only the rolled final payment.
    assert!((acc_after - 0.03333333333333333).abs() < 1e-9);
    assert!((dirty_after - 101.91754161175446).abs() < 1e-6);
    assert!((clean_after - 101.88420827842113).abs() < 1e-6);
    assert!(
        acc_after < acc_before,
        "Accrued should decrease after coupon"
    );
}
