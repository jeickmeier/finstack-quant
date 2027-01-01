//! Duration calculator tests (Macaulay and Modified).

use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::bond::{
    Bond, CallPut, CallPutSchedule, ProtectionWindow, ReturnFloorSpec,
};
use time::macros::date;

#[test]
fn test_duration_zero_coupon() {
    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2030 - 01 - 01);
    let mut bond = {
        let __issue = as_of;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.0).expect("valid rate fixture");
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
                .id("DUR1".into())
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
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(70.0);

    let curve =
        finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (5.0, 0.70)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::DurationMac],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let mac_dur = *result.get_measures().get("duration_mac").unwrap();
    assert!((mac_dur - 5.0).abs() < 0.01); // Zero coupon duration ≈ maturity (day count convention may give ~5.003)
}

#[test]
fn test_yield_duration_convexity_act_act_isma() {
    // ACT/ACT (ICMA) bonds (UK gilts, TIPS convention) must support the full
    // yield/duration/convexity path. Regression: these calculators used a
    // default DayCountContext and errored with MissingFrequencyForActActIsma.
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_valuations_fixed_income::bond::CashflowSpec;

    let as_of = date!(2025 - 01 - 15);
    let maturity = date!(2030 - 01 - 15);
    let mut bond = {
        let __issue = as_of;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.04).expect("valid rate fixture");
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
                .id("DUR-ISMA".into())
                .notional(Money::new(100.0, Currency::GBP).expect("valid money fixture"))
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
                .discount_curve_id("GBP-OIS".into())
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
    if let CashflowSpec::Fixed(spec) = &mut bond.cashflow_spec {
        spec.schedule
            .update(|input| input.day_count = DayCount::ActActIsma)
            .expect("valid schedule update");
        spec.schedule
            .update(|input| {
                input.business_day_convention =
                    finstack_quant_core::dates::BusinessDayConvention::Unadjusted
            })
            .expect("valid adjustment");
        spec.schedule
            .update(|input| input.calendar_id = Some("weekends_only".into()))
            .expect("valid schedule update");
    }
    bond.settlement_convention = Some(
        finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
            settlement_days: 0,
            settlement_calendar_id: Some("weekends_only".into()),
            ex_coupon_days: 0,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: None,
        },
    );
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(98.0);

    let curve = DiscountCurve::builder("GBP-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (10.0, 0.6376281516217733)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    let res = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Ytm, MetricId::DurationMac, MetricId::Convexity],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("ActActIsma yield/duration/convexity metrics must succeed");

    let ytm = *res.get_measures().get("ytm").unwrap();
    let d_mac = *res.get_measures().get("duration_mac").unwrap();
    let convexity = *res.get_measures().get("convexity").unwrap();
    assert!(ytm > 0.0 && ytm < 0.15, "unreasonable YTM {ytm}");
    assert!(d_mac > 1.0 && d_mac < 5.5, "unreasonable duration {d_mac}");
    assert!(convexity > 0.0, "convexity should be positive: {convexity}");
}

#[test]
fn test_modified_duration_matches_macaulay_over_yield() {
    // For a simple fixed bond, Duration_mod ≈ Duration_mac / (1 + y/m)
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;

    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2030 - 01 - 01);
    let bond = {
        let __issue = as_of;
        let __maturity = maturity;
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
                .id("DUR2".into())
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

    // Flat 5% curve
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act360)
        .knots([(0.0, 1.0), (10.0, 0.6065306597126334)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    let res = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Ytm, MetricId::DurationMac, MetricId::DurationMod],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let ytm = *res.get_measures().get("ytm").unwrap();
    let d_mac = *res.get_measures().get("duration_mac").unwrap();
    let d_mod = *res.get_measures().get("duration_mod").unwrap();

    // QuantLib ACT/360 discounting to Jan 2 settlement with US settlement
    // holidays and modified following payments gives USD 103.76582988765261.
    // Street yield and duration use the unadjusted semiannual 30/360 dates.
    assert!((ytm - 0.051396876275692886).abs() < 1e-4, "{ytm}");
    assert!((d_mac - 4.403502950296898).abs() < 1e-4, "{d_mac}");
    assert!((d_mod - 4.293175056687664).abs() < 1e-4, "{d_mod}");
}

#[test]
fn test_convexity_matches_semiannual_reference() {
    // Independent 30/360 cashflow moments for the USNY payment schedule.
    use finstack_quant_core::market_data::term_structures::DiscountCurve;

    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2030 - 01 - 01);
    let bond = {
        let __issue = as_of;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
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
                .id("CONV1".into())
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

    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (10.0, 0.6)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    let res = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Ytm, MetricId::Convexity],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let ytm = *res.get_measures().get("ytm").unwrap();
    let conv_closed = *res.get_measures().get("convexity").unwrap();

    assert!((ytm - 0.05176516368445106).abs() < 1e-4, "{ytm}");
    // Unscaled mathematical convexity (1/P) * d²P/dy² (VALUATIONS-BONDS-14).
    assert!(
        (conv_closed - 22.532_816_603_873_5).abs() < 1e-2,
        "{conv_closed}"
    );
}

fn callable_risk_bond(as_of: finstack_quant_core::dates::Date) -> Bond {
    use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
    let mut bond = {
        let __issue = as_of;
        let __maturity = date!(2032 - 01 - 01);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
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
                .id("CALLABLE-RISK".into())
                .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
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
    bond.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.01);
    bond.instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.03);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2028 - 01 - 01),
            end: date!(2028 - 01 - 01),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: vec![],
    });
    bond.instrument_pricing_overrides = InstrumentPricingOverrides::default()
        .with_quoted_clean_price_pct(105.0)
        .with_hw1f_sigma(0.01)
        .with_hw1f_mean_reversion(0.03);
    bond.instrument_pricing_overrides.model_config.tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    bond.instrument_pricing_overrides.model_config.tree_steps = Some(100);
    bond
}

fn callable_risk_market(
    as_of: finstack_quant_core::dates::Date,
) -> finstack_quant_core::market_data::context::MarketContext {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (7.0, 0.78)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    finstack_quant_core::market_data::context::MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

fn floor_only_risk_bond(as_of: finstack_quant_core::dates::Date) -> Bond {
    let mut bond = callable_risk_bond(as_of);
    bond.id = "FLOOR-ONLY-RISK".into();
    bond.call_put = None;
    bond.return_floor = Some(
        ReturnFloorSpec::moic(
            1.0,
            finstack_quant_valuations_fixed_income::bond::IssuePrice::Par,
            finstack_quant_valuations_fixed_income::bond::ProtectionWindow::Full,
        )
        .window(ProtectionWindow::Between {
            start: date!(2028 - 01 - 01),
            end: date!(2028 - 01 - 02),
        }),
    );
    bond
}

#[test]
fn test_callable_quoted_bond_defaults_to_workout_risk_basis() {
    let as_of = date!(2025 - 01 - 01);
    let market = callable_risk_market(as_of);
    let price = |bond: &Bond| {
        bond.price_with_metrics(
            &market,
            as_of,
            &[
                MetricId::DurationMod,
                MetricId::Convexity,
                MetricId::Dv01,
                MetricId::YieldDv01,
            ],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
    };

    let callable = callable_risk_bond(as_of);
    let mut bullet = callable.clone();
    bullet.call_put = None;

    let workout = price(&callable).expect("default callable risk metrics");
    let bullet_result = price(&bullet).expect("bullet risk metrics");
    for key in ["duration_mod", "convexity", "dv01", "yield_dv01"] {
        assert!(
            workout.get_measures()[key].is_finite(),
            "Non-finite workout {key}"
        );
        assert!(
            bullet_result.get_measures()[key].is_finite(),
            "Non-finite bullet {key}"
        );
    }
    assert!(
        workout.get_measures()["duration_mod"] < bullet_result.get_measures()["duration_mod"],
        "Workout duration {} should be shorter than bullet duration {}",
        workout.get_measures()["duration_mod"],
        bullet_result.get_measures()["duration_mod"]
    );

    // After retiring bond_risk_basis (VALUATIONS-BONDS-15), duration_mod is
    // always quoted-yield workout duration while dv01 is always direct curve risk.
    assert!(
        (workout.get_measures()["dv01"] - workout.get_measures()["yield_dv01"]).abs() > 1e-2,
        "Direct curve DV01 should differ from workout yield_dv01: {} vs {}",
        workout.get_measures()["dv01"],
        workout.get_measures()["yield_dv01"]
    );
}

#[test]
fn test_floor_only_bond_without_contractual_calls_is_rejected() {
    let as_of = date!(2025 - 01 - 01);
    let floor = floor_only_risk_bond(as_of);
    let market = callable_risk_market(as_of);
    // Return floors require separately authorized contractual issuer calls (VALUATIONS-BONDS-05 §1).
    let err = floor
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Ytm, MetricId::Ytw, MetricId::EmbeddedOptionValue],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect_err("floor-only bond without contractual calls must be rejected");
    assert!(
        err.to_string()
            .contains("return_floor requires separately authorized contractual issuer calls"),
        "unexpected error: {err}"
    );
}

/// After retiring bond_risk_basis (VALUATIONS-BONDS-15), an unquoted callable
/// bond's DV01 always uses direct parallel curve risk while yield_dv01 uses the
/// quoted-yield derivative.
#[test]
fn test_callable_no_quote_dv01_uses_direct_curve_risk() {
    let as_of = date!(2025 - 01 - 01);

    let mut callable = {
        let __issue = as_of;
        let __maturity = date!(2032 - 01 - 01);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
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
                .id("CALLABLE-NOQUOTE".into())
                .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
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
    callable
        .instrument_pricing_overrides
        .model_config
        .tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    callable
        .instrument_pricing_overrides
        .model_config
        .hw1f_sigma = Some(0.01);
    callable
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.03);
    callable
        .instrument_pricing_overrides
        .model_config
        .tree_steps = Some(100);
    callable.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2028 - 01 - 01),
            end: date!(2028 - 01 - 01),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: vec![],
    });
    let market = callable_risk_market(as_of);

    let result = callable
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Dv01, MetricId::YieldDv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("callable direct risk");

    let dv01 = result.get_measures()["dv01"];
    assert!(dv01 < 0.0);
    assert_ne!(
        dv01,
        result.get_measures()["yield_dv01"],
        "Direct curve DV01 must differ from yield_dv01"
    );
    // The unquoted callable must route to the general parallel curve risk
    // calculation and preserve optionality.
    use finstack_quant_valuations_core::metrics::sensitivities::dv01::{
        Dv01CalculatorConfig, UnifiedDv01Calculator,
    };
    use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};
    use std::sync::Arc;
    let mut context = MetricContext::new(
        Arc::new(callable),
        Arc::new(market),
        as_of,
        result.value,
        MetricContext::default_config(),
    );
    let expected = UnifiedDv01Calculator::new(Dv01CalculatorConfig::parallel_combined())
        .calculate(&mut context)
        .unwrap();
    assert!(expected < 0.0);
    assert!((dv01 - expected).abs() < 1e-8, "{dv01} vs {expected}");
}

#[test]
fn test_callable_workout_duration_uses_workout_yield_denominator() {
    use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;

    let as_of = date!(2025 - 01 - 01);
    let mut callable = callable_risk_bond(as_of);
    callable.instrument_pricing_overrides = InstrumentPricingOverrides::default()
        .with_quoted_clean_price_pct(115.0)
        .with_hw1f_sigma(0.01)
        .with_hw1f_mean_reversion(0.03);
    callable
        .instrument_pricing_overrides
        .model_config
        .tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    let market = callable_risk_market(as_of);

    let result = callable
        .price_with_metrics(
            &market,
            as_of,
            &[
                MetricId::Ytm,
                MetricId::Ytw,
                MetricId::DurationMac,
                MetricId::DurationMod,
                MetricId::YieldDv01,
            ],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("callable quoted bond workout metrics should compute");

    let ytm = result.get_measures()["ytm"];
    let ytw = result.get_measures()["ytw"];
    let duration_mac = result.get_measures()["duration_mac"];
    let duration_mod = result.get_measures()["duration_mod"];
    let yield_dv01 = result.get_measures()["yield_dv01"];
    // T+1 dirty price of 115.01388889 per 100 and the 2028 call.
    let expected_workout_mod = 2.8344922538034076;
    assert!(
        (duration_mac - 2.8344318702096767).abs() < 1e-10,
        "{:?}",
        result.get_measures()
    );
    assert!((ytw - (-0.000042606285940493246)).abs() < 1e-10);

    assert!(
        (ytm - ytw).abs() > 1e-3,
        "premium callable test must distinguish YTM from YTW: ytm={ytm}, ytw={ytw}"
    );
    assert!(
        (duration_mod - expected_workout_mod).abs() < 1e-10,
        "Workout duration_mod must use YTW denominator: got {duration_mod}, expected {expected_workout_mod}"
    );
    let expected_yield_dv01 = -326.0059771353614;
    assert!(
        (yield_dv01 - expected_yield_dv01).abs() < 0.10,
        "YieldDv01 must use workout dirty quote and workout duration: got {yield_dv01}, expected {expected_yield_dv01}"
    );
}
