use super::*;
use crate::bond::{Bond, CallPut, CallPutSchedule, CashflowSpec, MakeWholeSpec};
use crate::rates_credit::recovery_pv;
use finstack_quant_cashflows::builder::{CashFlowMeta, CashFlowSchedule};
use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, DayCountContext, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::money::Money;
use finstack_quant_models::trees::tree_framework::{LatticeSpread, NodeState, TreeValuator};
use finstack_quant_models::trees::two_factor_rates_credit::{
    RatesCreditCalibrationTargets, RatesCreditConfig, RatesCreditTree,
};
use time::macros::date;

fn node_test_valuator(
    payments: [f64; 2],
    terminal_redemption: f64,
    call: [Option<f64>; 2],
    put: [Option<f64>; 2],
    outstanding: f64,
    recovery_rate: Option<f64>,
    call_friction_cents: f64,
) -> BondValuator {
    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2026 - 01 - 01);
    let bond = {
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
            crate::bond::Bond::builder()
                .id("NODE-TEST".into())
                .notional(Money::from((100_i64, Currency::USD)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                    finstack_quant_cashflows::builder::FixedCouponSpec {
                        coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                        rate: __dec_rate,
                        schedule: __schedule,
                    },
                ))
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(crate::bond::BondSettlementConvention {
                    settlement_days: 1,
                    settlement_calendar_id: Some("usny".into()),
                    ex_coupon_days: 0,
                    ex_coupon_after_record: false,
                    ex_coupon_calendar_id: Some("usny".into()),
                })
                .build()
        })
    }
    .expect("bond");
    BondValuator {
        bond,
        cashflow_vec: payments.to_vec(),
        cashflow_components: vec![Vec::new(), Vec::new()],
        redemption_vec: vec![0.0, terminal_redemption],
        redemption_components: vec![Vec::new(), Vec::new()],
        call_vec: call.to_vec(),
        put_vec: put.to_vec(),
        outstanding_principal_vec: vec![outstanding, 0.0],
        time_steps: vec![0.0, 1.0],
        step_discount_factors: vec![1.0, 1.0],
        recovery_rate,
        call_friction_cents,
        exercise_today: true,
    }
}

#[test]
fn risky_hold_is_survival_weighted_before_exercise_and_current_payment_is_not() {
    let valuator = node_test_valuator(
        [5.0, 105.0],
        100.0,
        [None; 2],
        [None; 2],
        100.0,
        Some(0.4),
        0.0,
    );
    let rate: f64 = 0.03;
    let hazard: f64 = 0.10;
    let dt: f64 = 1.0;
    let interval_df = 0.9704455335485082;
    let state = NodeState {
        step: 0,
        interest_rate: Some(rate),
        hazard_rate: Some(hazard),
        shift: Some(0.0),
        df: Some(interval_df),
        ..NodeState::default()
    };
    let discounted_continuation = 97.04455335485082;

    let actual = valuator
        .claim_at_node(&state, discounted_continuation, dt)
        .expect("node value")
        .value();
    // One-year continuous fractional recovery of par, including USD 5 paid today.
    let expected = 96.56045290988502;
    assert!(
        (actual - expected).abs() < 1e-12,
        "actual={actual}, expected={expected}"
    );
}

#[test]
fn immediate_put_is_not_survival_discounted_and_ends_recovery_exposure() {
    let valuator = node_test_valuator(
        [5.0, 105.0],
        100.0,
        [None; 2],
        [Some(100.0), None],
        100.0,
        Some(0.4),
        0.0,
    );
    let state = NodeState {
        step: 0,
        interest_rate: Some(0.0),
        hazard_rate: Some(1.0),
        shift: Some(0.0),
        df: Some(1.0),
        ..NodeState::default()
    };

    let actual = valuator
        .claim_at_node(&state, 0.0, 1.0)
        .expect("node value")
        .value();
    assert_eq!(actual, 105.0);
}

#[test]
fn within_step_recovery_has_stable_zero_denominator_limit() {
    let weight = recovery_pv(0.1, 0.1, 1.0, 1.0).expect("recovery weight");
    assert!((weight - 0.10).abs() < 1e-12, "weight={weight}");
}

#[test]
fn deterministic_rates_credit_scalar_pass_matches_one_step_frp() {
    use finstack_quant_models::capture::{CaptureRequest, TreeWindow, with_capture};
    let valuator = node_test_valuator(
        [0.0, 100.0],
        100.0,
        [None; 2],
        [None; 2],
        100.0,
        Some(0.4),
        0.0,
    );
    let discount = 0.9704455335485082;
    let survival = 0.9048374180359595;
    let mut tree = RatesCreditTree::new(RatesCreditConfig {
        steps: 1,
        ..RatesCreditConfig::default()
    });
    tree.calibrate(&RatesCreditCalibrationTargets {
        times: vec![0.0, 1.0],
        discount_factors: vec![1.0, discount],
        integrated_hazards: vec![0.1],
        recovery_rate: 0.4,
    })
    .expect("calibration");

    let actual = valuator
        .price_deterministic_rates_credit(&tree, 0.0, Compounding::Continuous)
        .expect("scalar price");
    // One year at 3% risk-free and 10% hazard, 40% recovery of USD 100 paid at default.
    let recovery = 3.750909817828883;
    let expected = 91.56045290988502;
    assert!(
        (actual - expected).abs() < 1.0e-12,
        "actual={actual}, expected={expected}"
    );
    let request = CaptureRequest {
        paths: None,
        tree: Some(TreeWindow::default()),
    };
    for deterministic in [true, false] {
        let (pv, capture) = with_capture(Some(&request), || {
            if deterministic {
                valuator.price_deterministic_rates_credit(&tree, 0.0, Compounding::Continuous)
            } else {
                tree.price_with_node_coupons(LatticeSpread::continuous(0.0), &valuator, &[])
            }
        })
        .unwrap();
        let data = capture.unwrap().tree.unwrap();
        let node = data.nodes.iter().find(|node| node.step == 0).unwrap();
        assert!((node.recovery.unwrap() - recovery).abs() < 1e-12);
        assert!((node.discount_factor.unwrap() - discount).abs() < 1e-12);
        assert!((node.survival_probability.unwrap() - survival).abs() < 1e-12);
        assert!((pv - expected).abs() < 1e-12);
    }
}

#[test]
fn terminal_put_replaces_redemption_and_preserves_coupon() {
    let valuator = node_test_valuator(
        [50.0, 1050.0],
        1_000.0,
        [None; 2],
        [None, Some(1_100.0)],
        1_000.0,
        None,
        0.0,
    );
    let state = NodeState {
        oas_basis: Some(Compounding::Continuous),
        step: 1,
        ..NodeState::default()
    };

    let actual = valuator
        .claim_at_maturity(&state)
        .expect("terminal value")
        .value();
    assert_eq!(actual, 1_150.0);
}

#[test]
fn capture_terminal_bond_rights_preserves_redemption_and_coupon() -> finstack_quant_core::Result<()>
{
    use finstack_quant_models::capture::{CaptureRequest, TreeWindow, with_capture};
    use finstack_quant_models::trees::hull_white_tree::{HullWhiteTree, HullWhiteTreeConfig};
    use finstack_quant_models::trees::short_rate_tree::{ShortRateTree, ShortRateTreeConfig};

    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(date!(2025 - 01 - 01))
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (0.5, 0.98), (1.0, 0.96)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()?;
    let hw = HullWhiteTree::calibrate(HullWhiteTreeConfig::new(0.03, 0.01, 2), &curve, 1.0, &[])?;
    let mut joint = RatesCreditTree::new(RatesCreditConfig {
        steps: 2,
        ..RatesCreditConfig::default()
    });
    joint.calibrate(&RatesCreditCalibrationTargets {
        times: vec![0.0, 0.5, 1.0],
        discount_factors: vec![1.0, 0.98, 0.96],
        integrated_hazards: vec![0.010_050_335_853_501_442, 0.010_152_371_464_018_007],
        recovery_rate: 0.4,
    })?;
    let request = CaptureRequest {
        paths: None,
        tree: Some(TreeWindow {
            start_step: 2,
            levels: 1,
            ..TreeWindow::default()
        }),
    };
    for (put, call, action, exercise, raw) in [
        (Some(110.0), None, "put", Some(110.0), 115.0),
        (None, Some(95.0), "call", Some(95.0), 100.0),
        (None, Some(105.0), "hold", None, 105.0),
        (None, None, "maturity", None, 105.0),
    ] {
        let mut bond = node_test_valuator(
            [5.0, 105.0],
            100.0,
            [None, call],
            [None, put],
            100.0,
            Some(0.4),
            0.0,
        );
        bond.time_steps.insert(1, 0.5);
        bond.step_discount_factors = vec![1.0, 0.98, 0.96];
        bond.outstanding_principal_vec.insert(1, 100.0);
        bond.cashflow_vec.insert(1, 0.0);
        bond.redemption_vec.insert(1, 0.0);
        bond.cashflow_components
            .push(vec![(100.0, 0.0, 1.0), (5.0, 0.0, 1.0)]);
        bond.redemption_components.push(vec![(100.0, 0.0, 1.0)]);
        bond.call_vec.insert(1, None);
        bond.put_vec.insert(1, None);

        let check = |price: &dyn Fn() -> finstack_quant_core::Result<f64>| -> finstack_quant_core::Result<()> {
            let expected = price()?;
            let (pv, capture) = with_capture(Some(&request), price)?;
            assert_eq!(pv.to_bits(), expected.to_bits());
            let tree = capture.unwrap().tree.unwrap();
            tree.validate()?;
            assert_eq!(tree.root_value, Some(expected));
            for node in tree.nodes {
                assert_eq!(node.step, 2);
                assert_eq!(node.decision.as_deref(), Some(action));
                assert_eq!(node.put_value, put);
                assert_eq!(node.call_value, call);
                assert_eq!(node.call_friction, call.map(|_| 0.));
                assert_eq!(node.continuation, Some(100.0));
                assert_eq!(node.cashflow, Some(5.0));
                assert_eq!(node.exercise_value, exercise);
                assert_eq!(node.raw_value, Some(raw));
                assert_eq!(node.value, node.raw_value);
            }
            Ok(())
        };
        check(&|| joint.price_with_node_coupons(LatticeSpread::continuous(20.0), &bond, &[]))?;
        for basis in [Compounding::Continuous, Compounding::SEMI_ANNUAL] {
            check(&|| bond.price_with_hw_tree(&hw, 20.0, basis))?;
            check(&|| bond.price_deterministic_discount_curve(20.0, basis))?;
            check(&|| bond.price_deterministic_rates_credit(&joint, 20.0, basis))?;
            for config in [
                ShortRateTreeConfig::ho_lee(2, 0.01),
                ShortRateTreeConfig::bdt(2, 0.20),
                ShortRateTreeConfig::black_karasinski(2, 0.20, 0.1),
            ] {
                let mut tree = ShortRateTree::new(config);
                tree.calibrate(&curve, 1.0)?;
                check(&|| {
                    tree.price(
                        LatticeSpread {
                            compounding: basis,
                            ..LatticeSpread::continuous(20.0)
                        },
                        &bond,
                    )
                })?;
            }
        }
    }
    Ok(())
}

#[test]
fn call_friction_changes_threshold_but_not_holder_proceeds() {
    let valuator = node_test_valuator(
        [0.0, 100.0],
        100.0,
        [Some(100.0), None],
        [None; 2],
        100.0,
        None,
        100.0,
    );
    assert_eq!(valuator.apply_exercise(0, 100.5), 100.5);
    assert_eq!(valuator.apply_exercise(0, 101.5), 100.0);
}

#[test]
fn exercise_candidates_are_window_ends_and_interior_events_without_month_ends() {
    let dates = BondValuator::exercise_candidates(
        date!(2025 - 01 - 15),
        date!(2025 - 04 - 10),
        &[
            date!(2024 - 07 - 15),
            date!(2025 - 01 - 15),
            date!(2025 - 02 - 17),
            date!(2025 - 07 - 15),
        ],
    );
    // VALUATIONS-BONDS-04 §3: no synthetic month-end injection.
    assert_eq!(
        dates,
        vec![
            date!(2025 - 01 - 15),
            date!(2025 - 02 - 17),
            date!(2025 - 04 - 10)
        ]
    );
    assert!(
        BondValuator::exercise_candidates(date!(2025 - 02 - 01), date!(2025 - 01 - 01), &[])
            .is_empty()
    );
}

#[test]
fn a_call_on_a_holiday_coupon_date_settles_on_the_coupon_payment_node() {
    // 15 January 2029 is Martin Luther King Jr. Day on the usny calendar, so
    // the coupon of that date is paid, and the call settles, on the 16th.
    let as_of = date!(2025 - 01 - 15);
    let mut bond = {
        let __issue = date!(2024 - 01 - 15);
        let __maturity = date!(2030 - 01 - 15);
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
            crate::bond::Bond::builder()
                .id("HOLIDAY-CALL".into())
                .notional(Money::from((100_i64, Currency::USD)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                    finstack_quant_cashflows::builder::FixedCouponSpec {
                        coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                        rate: __dec_rate,
                        schedule: __schedule,
                    },
                ))
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(crate::bond::BondSettlementConvention {
                    settlement_days: 1,
                    settlement_calendar_id: Some("usny".into()),
                    ex_coupon_days: 0,
                    ex_coupon_after_record: false,
                    ex_coupon_calendar_id: Some("usny".into()),
                })
                .build()
        })
    }
    .expect("bond");
    assert_eq!(bond.cashflow_spec.calendar_id().expect("calendar"), "usny");
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2029 - 01 - 15),
            end: date!(2029 - 01 - 15),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: vec![],
    });
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (10.0, 0.67)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");
    let schedule = bond
        .full_cashflow_schedule(&market, as_of)
        .expect("schedule");

    let (times, prepared) =
        BondValuator::mandatory_grid_times_and_data(&bond, &schedule, as_of, DayCount::Act365F)
            .expect("grid");

    assert_eq!(prepared.exercise_dates, vec![date!(2029 - 01 - 16)]);
    let shortest_gap = times
        .windows(2)
        .map(|pair| pair[1] - pair[0])
        .fold(f64::INFINITY, f64::min);
    assert!(shortest_gap > 0.4, "near-duplicate grid times: {times:?}");
}

#[test]
fn explicit_grid_day_count_controls_event_mapping_when_curve_basis_differs() {
    let as_of = date!(2024 - 01 - 01);
    // A Friday, so the call settles on its contractual date.
    let exercise = date!(2024 - 06 - 28);
    let maturity = date!(2025 - 01 - 01);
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
            crate::bond::Bond::builder()
                .id("ACT365F-GRID".into())
                .notional(Money::from((100_i64, Currency::USD)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                    finstack_quant_cashflows::builder::FixedCouponSpec {
                        coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                        rate: __dec_rate,
                        schedule: __schedule,
                    },
                ))
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(crate::bond::BondSettlementConvention {
                    settlement_days: 1,
                    settlement_calendar_id: Some("usny".into()),
                    ex_coupon_days: 0,
                    ex_coupon_after_record: false,
                    ex_coupon_calendar_id: Some("usny".into()),
                })
                .build()
        })
    }
    .expect("bond");
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: exercise,
            end: exercise,
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: vec![],
    });
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act360)
        .knots([(0.0, 1.0), (1.1, 0.94)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");
    let horizon = DayCount::Act365F
        .year_fraction(as_of, maturity, DayCountContext::default())
        .expect("ACT/365F horizon");
    // The exercise time is 179/365 = 0.49041. On the curve's ACT/360
    // basis it would be 179/360 = 0.49722, which would snap to step 2.
    let grid = vec![0.0, 0.49, 0.497, horizon];

    let schedule = bond.full_cashflow_schedule(&market, as_of).unwrap();
    bond.tree_grid_policy = Some(crate::bond::TreeGridPolicy::SnappedSteps);
    let valuator = BondValuator::new_with_time_steps_and_day_count(
        bond,
        &market,
        as_of,
        grid,
        DayCount::Act365F,
        &schedule,
    )
    .expect("valuator");

    assert!(valuator.call_vec[1].is_some());
    assert!(valuator.call_vec[2].is_none());
}

#[test]
fn canonical_balance_replay_carries_historical_amortization_and_pik() {
    let issue = date!(2024 - 01 - 01);
    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2026 - 01 - 01);
    let money = |amount| Money::new(amount, Currency::USD).expect("valid money fixture");
    let schedule = CashFlowSchedule::from_flows(
        vec![
            {
                let cash = money(-1_000.0);
                CashFlowParams::new(issue, None, cash, CFKind::Notional, 0.0, None)
                    .with_principal(
                        finstack_quant_core::money::Money::zero(cash.currency()),
                        issue,
                    )
                    .build()
                    .expect("valid cashflow")
            },
            {
                let cash = money(200.0);
                CashFlowParams::new(
                    date!(2024 - 06 - 01),
                    None,
                    cash,
                    CFKind::Amortization,
                    0.0,
                    None,
                )
                .with_principal(cash.checked_neg(), date!(2024 - 06 - 01))
                .build()
                .expect("valid cashflow")
            },
            CashFlowParams::new(
                date!(2024 - 12 - 01),
                None,
                money(0.0),
                CFKind::Pik,
                0.0,
                None,
            )
            .with_principal(money(50.0), date!(2024 - 12 - 01))
            .build()
            .expect("valid cashflow"),
            {
                let cash = money(850.0);
                CashFlowParams::new(maturity, None, cash, CFKind::Notional, 0.0, None)
                    .with_principal(cash.checked_neg(), maturity)
                    .build()
                    .expect("valid cashflow")
            },
        ],
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: issue,
            balance: finstack_quant_core::money::Money::new(1_000.0, Currency::USD)
                .expect("valid notional fixture"),
            through_date: maturity,
        }),
        CashFlowMeta {
            issue_date: Some(issue),
            maturity: Some(maturity),
            ..finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            )
        },
    )
    .expect("valid schedule fixture");
    let mut bond = {
    let __schedule: finstack_quant_cashflows::builder::CashFlowSchedule = schedule;
    __schedule.validate().and_then(|()| {
        let __notional = __schedule.get_opening().ok_or_else(|| {
            finstack_quant_core::Error::Validation("tracked principal required".into())
        })?.balance;
        let __dates = __schedule.dates();
        if __dates.len() < 2 {
            return Err(finstack_quant_core::InputError::TooFewPoints.into());
        }
        let __issue = __schedule.get_meta().issue_date.unwrap_or(__dates[0]);
        let __maturity = __schedule.get_meta().maturity.unwrap_or(
            __dates.last().copied().ok_or(finstack_quant_core::InputError::TooFewPoints)?,
        );
        let __spec = crate::bond::CashflowSpec::fixed(
            0.0,
            finstack_quant_core::dates::Tenor::semi_annual(),
            finstack_quant_core::dates::DayCount::Act365F,
        )?;
        let __overrides = match None {
            Some(__p) => finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default().with_quoted_clean_price_pct(__p),
            None => finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default(),
        };
        __overrides.validate()?;
        crate::bond::Bond::builder()
            .id("SEASONED-PIK".into())
            .notional(__notional)
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(crate::bond::CashflowSpec::custom_with_conventions(__schedule, __spec.try_schedule().cloned().expect("schedule")))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .instrument_pricing_overrides(__overrides)

            .build()
    })
}
    .expect("custom bond");
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: as_of,
            end: as_of,
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: vec![CallPut {
            start: maturity,
            end: maturity,
            price_pct_of_par: 110.0,
            make_whole: None,
        }],
    });
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (1.0, 0.95)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    let valuator = BondValuator::new(bond, &market, as_of, 1.0, 4).expect("valuator");
    assert!((valuator.outstanding_principal_vec[0] - 850.0).abs() < 1e-12);
    assert_eq!(valuator.call_vec[0], Some(850.0));
    assert!((valuator.put_vec[4].expect("terminal put") - 935.0).abs() < 1e-12);
}

#[test]
fn as_of_coupon_and_amortization_are_paid_before_immediate_call() {
    let issue = date!(2024 - 01 - 01);
    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2026 - 01 - 01);
    let money = |amount| Money::new(amount, Currency::USD).expect("valid money fixture");
    let schedule = CashFlowSchedule::from_flows(
        vec![
            {
                let cash = money(-1_000.0);
                CashFlowParams::new(issue, None, cash, CFKind::Notional, 0.0, None)
                    .with_principal(
                        finstack_quant_core::money::Money::zero(cash.currency()),
                        issue,
                    )
                    .build()
                    .expect("valid cashflow")
            },
            CashFlowParams::new(as_of, None, money(50.0), CFKind::Fixed, 366.0 / 365.0, None)
                .with_accrual(
                    finstack_quant_core::cashflow::CashFlowAccrual::new(
                        issue,
                        as_of,
                        DayCount::Act365F,
                        None,
                        Default::default(),
                    )
                    .expect("contractual coupon"),
                )
                .build()
                .expect("valid cashflow"),
            {
                let cash = money(200.0);
                CashFlowParams::new(as_of, None, cash, CFKind::Amortization, 0.0, None)
                    .with_principal(cash.checked_neg(), as_of)
                    .build()
                    .expect("valid cashflow")
            },
            {
                let cash = money(800.0);
                CashFlowParams::new(maturity, None, cash, CFKind::Notional, 0.0, None)
                    .with_principal(cash.checked_neg(), maturity)
                    .build()
                    .expect("valid cashflow")
            },
        ],
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: issue,
            balance: finstack_quant_core::money::Money::new(1_000.0, Currency::USD)
                .expect("valid notional fixture"),
            through_date: maturity,
        }),
        CashFlowMeta {
            issue_date: Some(issue),
            maturity: Some(maturity),
            ..finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            )
        },
    )
    .expect("valid schedule fixture");
    let mut bond = {
    let __schedule: finstack_quant_cashflows::builder::CashFlowSchedule = schedule;
    __schedule.validate().and_then(|()| {
        let __notional = __schedule.get_opening().ok_or_else(|| {
            finstack_quant_core::Error::Validation("tracked principal required".into())
        })?.balance;
        let __dates = __schedule.dates();
        if __dates.len() < 2 {
            return Err(finstack_quant_core::InputError::TooFewPoints.into());
        }
        let __issue = __schedule.get_meta().issue_date.unwrap_or(__dates[0]);
        let __maturity = __schedule.get_meta().maturity.unwrap_or(
            __dates.last().copied().ok_or(finstack_quant_core::InputError::TooFewPoints)?,
        );
        let __spec = crate::bond::CashflowSpec::fixed(
            0.0,
            finstack_quant_core::dates::Tenor::semi_annual(),
            finstack_quant_core::dates::DayCount::Act365F,
        )?;
        let __overrides = match None {
            Some(__p) => finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default().with_quoted_clean_price_pct(__p),
            None => finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default(),
        };
        __overrides.validate()?;
        crate::bond::Bond::builder()
            .id("SAME-DAY-EXERCISE".into())
            .notional(__notional)
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(crate::bond::CashflowSpec::custom_with_conventions(__schedule, __spec.try_schedule().cloned().expect("schedule")))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .instrument_pricing_overrides(__overrides)

            .build()
    })
}
    .expect("bond");
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: as_of,
            end: as_of,
            price_pct_of_par: 90.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (1.0, 1.0)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    let valuator = BondValuator::new(bond, &market, as_of, 1.0, 1).expect("valuator");
    assert_eq!(valuator.cashflow_vec[0], 250.0);
    assert_eq!(valuator.outstanding_principal_vec[0], 800.0);
    assert_eq!(valuator.call_vec[0], Some(720.0));
    let price = valuator
        .price_deterministic_discount_curve(0.0, Compounding::Continuous)
        .expect("price");
    assert_eq!(price, 970.0);
}

#[test]
fn make_whole_reference_value_adds_near_coupon_accrued_once() {
    let issue = date!(2025 - 01 - 01);
    let exercise = date!(2025 - 06 - 30);
    let maturity = date!(2026 - 01 - 01);
    let mut bond = {
        let __issue = issue;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.10).expect("valid rate fixture");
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
            crate::bond::Bond::builder()
                .id("MAKE-WHOLE-ACCRUED".into())
                .notional(Money::from((1_000_i64, Currency::USD)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                    finstack_quant_cashflows::builder::FixedCouponSpec {
                        coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                        rate: __dec_rate,
                        schedule: __schedule,
                    },
                ))
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(crate::bond::BondSettlementConvention {
                    settlement_days: 1,
                    settlement_calendar_id: Some("usny".into()),
                    ex_coupon_days: 0,
                    ex_coupon_after_record: false,
                    ex_coupon_calendar_id: Some("usny".into()),
                })
                .build()
        })
    }
    .expect("bond");
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: exercise,
            end: exercise,
            price_pct_of_par: 50.0,
            make_whole: Some(MakeWholeSpec {
                reference_curve_id: "USD-OIS".into(),
                spread_bp: 0.0,
            }),
        }],
        puts: Vec::new(),
    });
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(issue)
        .knots([(0.0, 1.0), (1.0, 1.0)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");
    let flows = bond
        .pricing_dated_cashflows(&market, issue)
        .expect("cashflows");
    let first_future_date = flows
        .iter()
        .find_map(|(date, _)| (*date > exercise).then_some(*date))
        .expect("future coupon");
    assert_eq!(first_future_date, date!(2025 - 07 - 01));
    // At zero rates both USD 50 coupons and the entire principal remain.
    let reference_dirty = 1_100.0;
    let day_count = market
        .get_discount("USD-OIS")
        .expect("discount curve")
        .day_count();
    let exercise_time = day_count
        .year_fraction(issue, exercise, DayCountContext::default())
        .expect("exercise time");
    let maturity_time = day_count
        .year_fraction(issue, maturity, DayCountContext::default())
        .expect("maturity time");

    bond.tree_grid_policy = Some(crate::bond::TreeGridPolicy::SnappedSteps);
    let valuator = BondValuator::new_with_time_steps(
        bond,
        &market,
        issue,
        vec![0.0, exercise_time, maturity_time],
    )
    .expect("valuator");
    let dirty_call = valuator.call_vec[1].expect("make-whole call");

    assert!(
        (dirty_call - reference_dirty).abs() < 1.0e-10,
        "the dirty reference PV already contains accrued cash: call={dirty_call}, reference={reference_dirty}"
    );
}

#[test]
fn incompatible_same_date_put_above_call_is_rejected() {
    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2026 - 01 - 01);
    let exercise = date!(2025 - 07 - 01);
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
            crate::bond::Bond::builder()
                .id("BAD-BARRIERS".into())
                .notional(Money::from((100_i64, Currency::USD)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                    finstack_quant_cashflows::builder::FixedCouponSpec {
                        coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                        rate: __dec_rate,
                        schedule: __schedule,
                    },
                ))
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(crate::bond::BondSettlementConvention {
                    settlement_days: 1,
                    settlement_calendar_id: Some("usny".into()),
                    ex_coupon_days: 0,
                    ex_coupon_after_record: false,
                    ex_coupon_calendar_id: Some("usny".into()),
                })
                .build()
        })
    }
    .expect("bond");
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: exercise,
            end: exercise,
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: vec![CallPut {
            start: exercise,
            end: exercise,
            price_pct_of_par: 101.0,
            make_whole: None,
        }],
    });
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (1.0, 0.95)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    bond.tree_grid_policy = Some(crate::bond::TreeGridPolicy::SnappedSteps);
    let error = BondValuator::new(bond, &market, as_of, 1.0, 12)
        .err()
        .expect("crossed barriers must fail");
    assert!(error.to_string().contains("incompatible call/put barriers"));
}

/// Item 8 regression: off-grid coupons on the **non-exercise** path are
/// distributed across the two bracketing tree steps, and each distributed
/// piece must carry the discount-factor correction that moves it from the
/// coupon's true time to its destination step time — exactly as the
/// exercise-coincident path does via `value_at_step_time`.
#[test]
fn off_grid_nonexercise_cashflows_carry_df_correction() {
    let as_of = date!(2025 - 01 - 01);
    // Call snapped to its own step; the annual coupons below land off-grid
    // and take the distributed (non-exercise) mapping path.
    let call_date = date!(2031 - 06 - 15);
    let maturity = date!(2032 - 01 - 01);
    let tree_steps = 9;
    let mut bond = {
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
            crate::bond::Bond::builder()
                .id("OFF-GRID-NONEX-CF".into())
                .notional(Money::from((1_000_i64, Currency::USD)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                    finstack_quant_cashflows::builder::FixedCouponSpec {
                        coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                        rate: __dec_rate,
                        schedule: __schedule,
                    },
                ))
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(crate::bond::BondSettlementConvention {
                    settlement_days: 1,
                    settlement_calendar_id: Some("usny".into()),
                    ex_coupon_days: 0,
                    ex_coupon_after_record: false,
                    ex_coupon_calendar_id: Some("usny".into()),
                })
                .build()
        })
    }
    .expect("bond");
    bond.cashflow_spec =
        CashflowSpec::fixed(0.06, Tenor::annual(), DayCount::Act365F).expect("finite test coupon");
    bond.quote_compounding =
        finstack_quant_core::math::Compounding::Periodic(std::num::NonZeroU32::MIN);
    bond.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.01);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: call_date,
            end: call_date,
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: vec![],
    });

    // Strongly sloped curve so a DF-correction error would be material.
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (7.0, 0.50)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");
    let valuator = BondValuator::new(
        {
            let mut b = bond;
            b.tree_grid_policy = Some(crate::bond::TreeGridPolicy::SnappedSteps);
            b
        },
        &market,
        as_of,
        7.002739726027397,
        tree_steps,
    )
    .expect("tree");
    // Offline allocation of the annual ACT/365F coupons. Each USD amount
    // reflects its weekend roll and the 0.5 terminal curve knot.
    let expected = [
        0.0,
        41.955174481506496,
        42.74794634230147,
        43.08667418168669,
        52.31111452907828,
        50.90926026063928,
        42.388712745840095,
        43.12840832349013,
        43.84018366696007,
        1060.0,
    ];
    assert_eq!(valuator.cashflow_vec.len(), expected.len());
    for (index, amount) in expected.into_iter().enumerate() {
        let actual = valuator.cashflow_vec[index];
        assert!(
            (actual - amount).abs() < 1e-9,
            "step {index}: {actual} vs {amount}"
        );
    }
}

/// Regression: a coupon whose raw step index lands in (0, 1)
/// (i.e. inside the first time step) must keep its `(1 - weight)` share at
/// step 0. The old guard `step_idx > 0` silently dropped that share,
/// leaking up to a full coupon of PV for any callable bond valued within
/// one tree step of a coupon date.
#[test]
fn coupon_inside_first_time_step_books_share_at_step_zero() {
    let as_of = date!(2025 - 01 - 01);
    let call_date = date!(2031 - 06 - 15);
    let maturity = date!(2035 - 01 - 01);
    // 10y with 9 steps -> dt ≈ 1.11y, so the first annual coupon (t ≈ 1.0)
    // has raw index ≈ 0.9 ∈ (0, 1) and splits across steps 0 and 1.
    let tree_steps = 9;
    let mut bond = {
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
            crate::bond::Bond::builder()
                .id("FIRST-STEP-COUPON".into())
                .notional(Money::from((1_000_i64, Currency::USD)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                    finstack_quant_cashflows::builder::FixedCouponSpec {
                        coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                        rate: __dec_rate,
                        schedule: __schedule,
                    },
                ))
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(crate::bond::BondSettlementConvention {
                    settlement_days: 1,
                    settlement_calendar_id: Some("usny".into()),
                    ex_coupon_days: 0,
                    ex_coupon_after_record: false,
                    ex_coupon_calendar_id: Some("usny".into()),
                })
                .build()
        })
    }
    .expect("bond");
    bond.cashflow_spec =
        CashflowSpec::fixed(0.06, Tenor::annual(), DayCount::Act365F).expect("finite test coupon");
    bond.quote_compounding =
        finstack_quant_core::math::Compounding::Periodic(std::num::NonZeroU32::MIN);
    bond.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.01);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: call_date,
            end: call_date,
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: vec![],
    });

    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (10.0, 0.60)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");
    let valuator = BondValuator::new(
        {
            let mut b = bond;
            b.tree_grid_policy = Some(crate::bond::TreeGridPolicy::SnappedSteps);
            b
        },
        &market,
        as_of,
        10.005479452054795,
        tree_steps,
    )
    .expect("tree");
    // Offline allocation of the annual ACT/365F coupons. Each USD amount
    // reflects its weekend roll and the 0.6 terminal curve knot.
    let expected = [
        5.729301414965773,
        65.80349710567133,
        65.58737625323806,
        66.15408015157281,
        66.1174623868269,
        66.08539560745245,
        66.15293148484676,
        65.88969746002496,
        66.46897628830885,
        1066.5002853377146,
    ];
    assert_eq!(valuator.cashflow_vec.len(), expected.len());
    for (index, amount) in expected.into_iter().enumerate() {
        let actual = valuator.cashflow_vec[index];
        assert!(
            (actual - amount).abs() < 1e-9,
            "step {index}: {actual} vs {amount}"
        );
    }
}

#[test]
fn exercise_date_cashflows_are_adjusted_to_snapped_step_time() {
    let as_of = date!(2025 - 01 - 01);
    let call_date = date!(2027 - 01 - 01);
    let maturity = date!(2030 - 01 - 01);
    let tree_steps = 7;
    let mut bond = {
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
            crate::bond::Bond::builder()
                .id("OFF-GRID-CALL-CF".into())
                .notional(Money::from((1_000_i64, Currency::USD)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                    finstack_quant_cashflows::builder::FixedCouponSpec {
                        coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                        rate: __dec_rate,
                        schedule: __schedule,
                    },
                ))
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(crate::bond::BondSettlementConvention {
                    settlement_days: 1,
                    settlement_calendar_id: Some("usny".into()),
                    ex_coupon_days: 0,
                    ex_coupon_after_record: false,
                    ex_coupon_calendar_id: Some("usny".into()),
                })
                .build()
        })
    }
    .expect("bond");
    bond.cashflow_spec =
        CashflowSpec::fixed(0.06, Tenor::annual(), DayCount::Act365F).expect("finite test coupon");
    bond.quote_compounding =
        finstack_quant_core::math::Compounding::Periodic(std::num::NonZeroU32::MIN);
    bond.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.01);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: call_date,
            end: call_date,
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: vec![],
    });

    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (5.0, 0.55)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");
    // January 1, 2027 falls between steps two and three. At the nearest
    // grid date the USD 60 coupon reflects the 55% five-year discount factor.
    let valuator = BondValuator::new(
        {
            let mut b = bond;
            b.tree_grid_policy = Some(crate::bond::TreeGridPolicy::SnappedSteps);
            b
        },
        &market,
        as_of,
        5.002739726027397,
        tree_steps,
    )
    .expect("tree");
    assert!(valuator.call_vec[3].is_some());
    let actual = valuator.cashflow_vec[3];
    assert!(
        (actual - 61.04223561024716).abs() < 1e-10,
        "step three: {actual}"
    );
}

#[test]
fn two_year_callable_zeros_reproduce_independent_midpoint_prices() -> finstack_quant_core::Result<()>
{
    use finstack_quant_models::trees::short_rate_tree::{ShortRateTree, ShortRateTreeConfig};
    use std::f64::consts::LN_2;
    // Financial decisions 004–006. Independent rational controls for the
    // two-step Simple trees, USD 100 face, midpoint call after one year.
    // The two bracketing states each receive +1/48 of their hold gap under
    // the prescribed kink correction. The resulting prices are 19000/297,
    // 425/22 and 13656875/182952. Allow 1e-9 USD for the fitted shifts.
    let issue = date!(2025 - 01 - 07);
    let call = date!(2026 - 01 - 07);
    let maturity = date!(2027 - 01 - 07);
    for (config, two_year_discount, call_price, expected) in [
        (
            ShortRateTreeConfig::ho_lee(2, 2.),
            1.0101010101010102,
            111.11111111111111,
            63.97306397306397,
        ),
        (
            ShortRateTreeConfig::bdt(2, LN_2),
            0.24675324675324675,
            27.142857142857142,
            19.318181818181817,
        ),
        (
            ShortRateTreeConfig::black_karasinski(2, 0.544078958313082, LN_2),
            0.7510166601075692,
            87.12121212121212,
            74.64731186322095,
        ),
    ] {
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(issue)
            .day_count(DayCount::Act365F)
            .knots([(0., 1.), (1., 0.9090909090909091), (2., two_year_discount)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Error)
            .build()?;
        let mut bond = Bond::zero_coupon(
            "MIDPOINT-CALL",
            Money::from((100_i64, Currency::USD)),
            issue,
            maturity,
            Compounding::Continuous,
            "USD-OIS",
        )?;
        bond.call_put = Some(CallPutSchedule {
            calls: vec![CallPut {
                start: call,
                end: call,
                price_pct_of_par: call_price,
                make_whole: None,
            }],
            puts: vec![],
        });
        let mut tree = ShortRateTree::new(config.with_compounding(Compounding::Simple));
        tree.calibrate(&curve, 2.)?;
        let market = MarketContext::new().insert(curve)?;
        let owner = BondValuator::new(bond, &market, issue, 2., 2)?;
        let actual = tree.price(LatticeSpread::continuous(0.), &owner)?;
        assert!(
            (actual - expected).abs() < 1e-9,
            "{call_price}: {actual} versus {expected}"
        );
    }
    Ok(())
}
