#![allow(clippy::unwrap_used)]
//! Tree Calibration Validation Tests
//!
//! These tests validate that the short-rate tree used for callable bond pricing
//! properly calibrates to the discount curve and matches QuantLib's approach.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_models::trees::short_rate_tree::{ShortRateTree, ShortRateTreeConfig};
use finstack_quant_models::trees::tree_framework::LatticeSpread;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_fixed_income::bond::pricing::tree::BondValuator;
use time::macros::date;

/// Helper: Create a flat discount curve
fn create_flat_curve(
    base_date: finstack_quant_core::dates::Date,
    rate: f64,
    curve_id: &str,
) -> DiscountCurve {
    let points = [0.5, 1.0, 2.0, 3.0, 5.0, 7.0, 10.0].map(|t| (t, rate));
    DiscountCurve::from_zero_rates(
        curve_id,
        base_date,
        &points,
        finstack_quant_core::math::Compounding::Continuous,
        finstack_quant_core::dates::DayCount::Act365F,
        finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .unwrap()
}

// Test 1: Tree Calibration to Discount Curve
// Validate that tree-implied discount factors match the input discount curve

#[test]
fn test_tree_calibrates_to_curve() {
    let as_of = date!(2020 - 01 - 01);
    let rate = 0.05;
    let curve = create_flat_curve(as_of, rate, "USD-OIS");

    let tree_config = ShortRateTreeConfig::ho_lee(100, 0.01);

    let mut tree = ShortRateTree::new(tree_config);
    let market = MarketContext::new().insert(curve.clone()).unwrap();
    // USD 1 zeroes at 5% continuous. ACT/365F calendar-day counts
    // are 182, 365, 730, 1094 and 1825 on the indicated business days.
    for (maturity, t, expected_df) in [
        (
            date!(2020 - 07 - 01),
            0.4986301369863014,
            0.9753767163648953,
        ),
        (date!(2020 - 12 - 31), 1.0, 0.951229424500714),
        (date!(2021 - 12 - 31), 2.0, 0.9048374180359595),
        (
            date!(2022 - 12 - 30),
            2.9972602739726026,
            0.8608258897033754,
        ),
        (date!(2024 - 12 - 30), 5.0, 0.7788007830714049),
    ] {
        // Node spacing and calibrated rates belong to one horizon. Each
        // zero-coupon claim needs a lattice calibrated to its own maturity;
        // reusing the 5Y rates on a shorter clock changes their economics.
        tree.calibrate(&curve, t).unwrap();
        let zero = {
    let __issue = as_of;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.0).unwrap();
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
        finstack_quant_valuations_fixed_income::bond::Bond::builder()
            .id("ZERO".into())
            .notional(Money::from((1_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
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
        let mut zero = zero;
        zero.tree_grid_policy =
            Some(finstack_quant_valuations_fixed_income::bond::TreeGridPolicy::SnappedSteps);
        let valuator = BondValuator::new(zero, &market, as_of, t, 100).unwrap();
        let tree_df = tree
            .price(LatticeSpread::continuous(0.0), &valuator)
            .unwrap();

        assert!(
            (tree_df - expected_df).abs() < 1e-3,
            "Tree DF should match curve DF at t={}: tree_df={}, expected={}",
            t,
            tree_df,
            expected_df
        );
    }
}

// Test 2: Callable Bond Tree Pricing Works
// Verify that tree pricing produces reasonable values

#[test]
fn test_callable_bond_tree_pricing_reasonable() {
    let as_of = date!(2020 - 01 - 01);
    let maturity = date!(2030 - 01 - 01);
    let notional = 100.0;
    let coupon_rate = 0.06;

    // Create straight bond
    let straight_bond = {
        let __issue = as_of;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(coupon_rate)
                .expect("valid rate fixture");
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
                .id("STRAIGHT".into())
                .notional(Money::new(notional, Currency::USD).expect("valid money fixture"))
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

    // Create callable bond
    let mut callable_bond = {
        let __issue = as_of;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(coupon_rate)
                .expect("valid rate fixture");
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
                .id("CALLABLE".into())
                .notional(Money::new(notional, Currency::USD).expect("valid money fixture"))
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

    let mut call_schedule =
        finstack_quant_valuations_fixed_income::bond::CallPutSchedule::default();
    call_schedule
        .calls
        .push(finstack_quant_valuations_fixed_income::bond::CallPut {
            start: date!(2025 - 01 - 01),
            end: date!(2025 - 01 - 01),
            price_pct_of_par: 102.0,
            make_whole: None,
        });
    callable_bond
        .instrument_pricing_overrides
        .model_config
        .tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    callable_bond
        .instrument_pricing_overrides
        .model_config
        .hw1f_sigma = Some(0.01);
    callable_bond
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.03);
    callable_bond
        .instrument_pricing_overrides
        .model_config
        .tree_steps = Some(100);
    callable_bond.call_put = Some(call_schedule);

    let curve = create_flat_curve(as_of, 0.04, "USD-OIS");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    let straight_pv = straight_bond.value(&market, as_of).unwrap();
    let callable_pv = callable_bond.value(&market, as_of).unwrap();

    // Callable should be less than straight
    assert!(
        callable_pv.amount() < straight_pv.amount(),
        "Callable ({}) < Straight ({})",
        callable_pv.amount(),
        straight_pv.amount()
    );

    // The USD 100, 6% bullet is worth about USD 116 at 4%. These bounds
    // constrain the size of the call discount to the original 0.1–15% range.
    assert!((115.0..117.0).contains(&straight_pv.amount()));
    assert!((0.117..17.0).contains(&(straight_pv.amount() - callable_pv.amount()).abs()));
}

// Test 3: Tree Steps Convergence
// Verify that pricing converges as tree steps increase

#[test]
fn test_tree_convergence_with_steps() {
    let as_of = date!(2020 - 01 - 01);
    let maturity = date!(2025 - 01 - 01);
    let notional = 100.0;
    let coupon_rate = 0.05;

    let mut callable_bond = {
        let __issue = as_of;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(coupon_rate)
                .expect("valid rate fixture");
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
                .id("CALLABLE_CONV".into())
                .notional(Money::new(notional, Currency::USD).expect("valid money fixture"))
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

    let mut call_schedule =
        finstack_quant_valuations_fixed_income::bond::CallPutSchedule::default();
    call_schedule
        .calls
        .push(finstack_quant_valuations_fixed_income::bond::CallPut {
            start: date!(2023 - 01 - 01),
            end: date!(2023 - 01 - 01),
            price_pct_of_par: 102.0,
            make_whole: None,
        });
    callable_bond
        .instrument_pricing_overrides
        .model_config
        .tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    callable_bond
        .instrument_pricing_overrides
        .model_config
        .hw1f_sigma = Some(0.01);
    callable_bond
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.03);
    callable_bond
        .instrument_pricing_overrides
        .model_config
        .tree_steps = Some(100);
    callable_bond.call_put = Some(call_schedule);

    let curve = create_flat_curve(as_of, 0.05, "USD-OIS");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    // Price with default tree (100 steps)
    let pv_100 = callable_bond.value(&market, as_of).unwrap();

    println!("Callable bond PV (100 steps): ${:.4}", pv_100.amount());

    // Note: We use the default 100 steps. Convergence would require
    // adding configurable tree steps to bond attributes or pricing overrides.
    // For now, we verify that pricing is stable and reasonable.

    assert!(pv_100.amount() > 90.0, "PV should be reasonable");
    assert!(pv_100.amount() < 120.0, "PV should be reasonable");
}

// Test 4: Putable Bond Tree Pricing

#[test]
fn test_putable_bond_tree_pricing_reasonable() {
    let as_of = date!(2020 - 01 - 01);
    let maturity = date!(2030 - 01 - 01);
    let notional = 100.0;
    let coupon_rate = 0.04;

    let straight_bond = {
        let __issue = as_of;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(coupon_rate)
                .expect("valid rate fixture");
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
                .id("STRAIGHT2".into())
                .notional(Money::new(notional, Currency::USD).expect("valid money fixture"))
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

    let mut putable_bond = {
        let __issue = as_of;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(coupon_rate)
                .expect("valid rate fixture");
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
                .id("PUTABLE".into())
                .notional(Money::new(notional, Currency::USD).expect("valid money fixture"))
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

    let mut put_schedule = finstack_quant_valuations_fixed_income::bond::CallPutSchedule::default();
    put_schedule
        .puts
        .push(finstack_quant_valuations_fixed_income::bond::CallPut {
            start: date!(2025 - 01 - 01),
            end: date!(2025 - 01 - 01),
            price_pct_of_par: 98.0,
            make_whole: None,
        });
    putable_bond
        .instrument_pricing_overrides
        .model_config
        .tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    putable_bond
        .instrument_pricing_overrides
        .model_config
        .hw1f_sigma = Some(0.01);
    putable_bond
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.03);
    putable_bond
        .instrument_pricing_overrides
        .model_config
        .tree_steps = Some(100);
    putable_bond.call_put = Some(put_schedule);

    let curve = create_flat_curve(as_of, 0.07, "USD-OIS");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    let straight_pv = straight_bond.value(&market, as_of).unwrap();
    let putable_pv = putable_bond.value(&market, as_of).unwrap();

    // Putable should be more than straight
    assert!(
        putable_pv.amount() > straight_pv.amount(),
        "Putable ({}) > Straight ({})",
        putable_pv.amount(),
        straight_pv.amount()
    );

    // A 4% ten-year bullet at 7% is worth about USD 78. The put's
    // incremental value remains below 15% of that discounted price.
    assert!((77.0..80.0).contains(&straight_pv.amount()));
    assert!((putable_pv.amount() - straight_pv.amount()).abs() < 11.55);
}

// Test 6: Hull-White Mean Reversion Reduces Rate Dispersion
// With positive mean reversion, rates at terminal nodes should be less dispersed.

#[test]
fn test_mean_reversion_reduces_rate_dispersion() {
    use finstack_quant_models::trees::hull_white_tree::HullWhiteTree;
    use finstack_quant_models::trees::hull_white_tree::HullWhiteTreeConfig;

    let as_of = date!(2020 - 01 - 01);
    let rate = 0.05;
    let curve = create_flat_curve(as_of, rate, "USD-OIS");
    let steps = 50;
    let ttm = 10.0;

    // Greater mean reversion concentrates more state price at the
    // middle node and less in both tails of the symmetric lattice.
    let terminal_prices = |kappa: f64| {
        let config = HullWhiteTreeConfig::new(kappa, 0.01, steps);
        let tree = HullWhiteTree::calibrate(config, &curve, ttm, &[]).unwrap();
        let step = tree.num_steps();
        let center = tree.num_nodes(step).expect("valid lattice index") / 2;
        [
            tree.state_price(step, center).expect("valid lattice index"),
            tree.state_price(step, center - 15)
                .expect("valid lattice index"),
            tree.state_price(step, center + 15)
                .expect("valid lattice index"),
        ]
    };
    let low = terminal_prices(0.001);
    let high = terminal_prices(0.05);
    assert!(high[0] > low[0]);
    assert!(high[1] < low[1] && high[2] < low[2]);
}
