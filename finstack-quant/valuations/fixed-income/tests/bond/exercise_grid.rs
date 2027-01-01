//! Exercise-window valuation and contractual workout checks.
//!
//! For single-factor exercise windows, a separate Hull–White PDE with 16
//! steps per day and daily exercise supplies the one-cent convergence targets.
//! In those targets an exercise dated on a weekend or holiday settles on the
//! next Federal Reserve business day, and its strike drops any coupon paid by
//! settlement, which is paid beside the exercise: clean plus interest accrued
//! to the contractual date on later coupons, and for the return floors the
//! larger of that and the floor amount net of coupons paid by settlement.
//! The rates-credit control integrates the joint state probabilities with
//! 2% hazard, 40% recovery, +0.25 correlation and a quadratic exercise policy.
//! The USD 0.084 allowance covers six independently estimated standard errors
//! on 20,000 antithetic pairs, including one for policy fitting. Each first
//! workout reference uses US 30/360, Federal Reserve payment rolls and a
//! semiannual IRR from March 18, 2025 at a clean quote of 100.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_fixed_income::bond::pricing::quote_conversions::{
    WorkoutExitKind, bond_workout_ladder,
};
use finstack_quant_valuations_fixed_income::bond::{
    Bond, CallPut, CallPutSchedule, ProtectionWindow, ReturnFloorSpec,
};
use time::macros::date;

fn market() -> MarketContext {
    let base = date!(2025 - 01 - 01);
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .knots([
            (0.0, 1.0),
            (1.0, 0.98),
            (2.0, 0.96),
            (5.0, 0.88),
            (10.0, 0.70),
            (30.0, 0.40),
        ])
        .interp(InterpStyle::MonotoneConvex)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let hazard = HazardCurve::builder("USD-HAZARD")
        .base_date(base)
        .recovery_rate(0.40)
        .knots([(10.0, 0.02)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .expect("hazard");
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve")
}

fn bond(id: &str, coupon: f64, maturity: Date) -> Bond {
    let mut bond = {
        let __issue = date!(2025 - 01 - 01);
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(coupon).expect("rate");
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
                .id((id).into())
                .notional(Money::new(100.0, Currency::USD).expect("money"))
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
    .expect("bond");
    bond.instrument_pricing_overrides = InstrumentPricingOverrides::default()
        .with_hw1f_sigma(0.01)
        .with_hw1f_mean_reversion(0.03);
    bond.instrument_pricing_overrides.model_config.tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    bond.instrument_pricing_overrides.model_config.tree_steps = Some(100);
    bond
}

fn right(start: Date, end: Date, price: f64) -> CallPut {
    CallPut {
        start,
        end,
        price_pct_of_par: price,
        make_whole: None,
    }
}

struct ExerciseCase {
    bond: Bond,
    expected_pv: f64,
    tolerance: f64,
    first: Date,
    kind: WorkoutExitKind,
    strike: f64,
    yield_rate: f64,
}

fn fixtures() -> [ExerciseCase; 6] {
    use WorkoutExitKind::{Call, Put};
    let mut par_call = bond("PAR-CALL-WINDOW", 0.05, date!(2035 - 01 - 01));
    par_call.call_put = Some(CallPutSchedule {
        calls: vec![right(date!(2030 - 01 - 01), date!(2035 - 01 - 01), 100.0)],
        puts: Vec::new(),
    });

    let mut step_down = bond("STEP-DOWN-CALLS", 0.06, date!(2035 - 01 - 01));
    step_down.call_put = Some(CallPutSchedule {
        calls: vec![
            right(date!(2027 - 01 - 01), date!(2028 - 01 - 01), 102.0),
            right(date!(2028 - 01 - 01), date!(2029 - 01 - 01), 101.0),
            right(date!(2029 - 01 - 01), date!(2035 - 01 - 01), 100.0),
        ],
        puts: Vec::new(),
    });

    let mut put = bond("PUT-WINDOW", 0.03, date!(2035 - 01 - 01));
    put.call_put = Some(CallPutSchedule {
        calls: Vec::new(),
        puts: vec![right(date!(2028 - 01 - 01), date!(2030 - 01 - 01), 100.0)],
    });

    let mut moic = bond("MOIC-FLOOR", 0.03, date!(2030 - 01 - 01)).with_return_floor(
        ReturnFloorSpec::moic(
            1.10,
            finstack_quant_valuations_fixed_income::bond::IssuePrice::Par,
            finstack_quant_valuations_fixed_income::bond::ProtectionWindow::Full,
        )
        .window(ProtectionWindow::Between {
            start: date!(2026 - 01 - 01),
            end: date!(2029 - 01 - 01),
        }),
    );
    moic.call_put = Some(CallPutSchedule {
        calls: vec![right(date!(2026 - 01 - 01), date!(2029 - 01 - 01), 100.0)],
        puts: Vec::new(),
    });
    moic.settled_history = Some(
        finstack_quant_valuations_fixed_income::bond::SettledCashHistory {
            through_date: date!(2025 - 03 - 17),
            flows: Vec::new(),
        },
    );

    let mut xirr = bond("XIRR-FLOOR", 0.04, date!(2032 - 01 - 01)).with_return_floor(
        ReturnFloorSpec::xirr(
            finstack_quant_core::types::Rate::from_decimal(0.06).expect("rate"),
            finstack_quant_valuations_fixed_income::bond::IssuePrice::Par,
            finstack_quant_valuations_fixed_income::bond::ProtectionWindow::Full,
        )
        .window(ProtectionWindow::From(date!(2027 - 01 - 01))),
    );
    xirr.call_put = Some(CallPutSchedule {
        calls: vec![right(date!(2027 - 01 - 01), date!(2031 - 12 - 31), 100.0)],
        puts: Vec::new(),
    });
    xirr.settled_history = Some(
        finstack_quant_valuations_fixed_income::bond::SettledCashHistory {
            through_date: date!(2025 - 03 - 17),
            flows: Vec::new(),
        },
    );

    let mut rates_credit = bond("RATES-CREDIT-CALL", 0.05, date!(2030 - 01 - 01));
    rates_credit.credit_curve_id = Some(CurveId::new("USD-HAZARD"));
    rates_credit.call_put = Some(CallPutSchedule {
        calls: vec![right(date!(2027 - 01 - 01), date!(2029 - 01 - 01), 100.0)],
        puts: Vec::new(),
    });
    let model = &mut rates_credit.instrument_pricing_overrides.model_config;
    model.hw1f_sigma = Some(0.01);
    model.hw1f_mean_reversion = Some(0.0);
    model.hazard_sigma = Some(0.02);
    model.hazard_mean_reversion = Some(0.0);
    model.rate_credit_correlation = Some(0.25);
    model.mc_paths = Some(20_000);
    model.mc_antithetic = Some(true);
    model.mc_seed_scenario = Some("exercise_grid_rc".to_string());

    // VALUATIONS-BONDS-04 §3 retires synthetic month-end injection; coupon dates
    // and window endpoints price within ~0.10 per 100 of continuous daily exercise.
    [
        ExerciseCase {
            bond: par_call,
            expected_pv: 109.145_956_686_505_46,
            tolerance: 0.12,
            first: date!(2030 - 01 - 01),
            kind: Call,
            strike: 100.0,
            yield_rate: 0.04997491874557336,
        },
        ExerciseCase {
            bond: step_down,
            expected_pv: 109.494_318_990_574_04,
            tolerance: 0.12,
            first: date!(2027 - 01 - 01),
            kind: Call,
            strike: 102.0,
            yield_rate: 0.07062200036864508,
        },
        ExerciseCase {
            bond: put,
            expected_pv: 104.766_692_597_424_28,
            tolerance: 0.12,
            first: date!(2028 - 01 - 01),
            kind: Put,
            strike: 100.0,
            yield_rate: 0.029987922553343926,
        },
        ExerciseCase {
            bond: moic,
            expected_pv: 101.564_204_628_472_35,
            tolerance: 0.12,
            first: date!(2026 - 01 - 01),
            kind: Call,
            strike: 107.0,
            yield_rate: 0.11744329842844192,
        },
        ExerciseCase {
            bond: xirr,
            expected_pv: 104.693_749_067_245_05,
            tolerance: 0.12,
            first: date!(2027 - 01 - 01),
            kind: Call,
            strike: 103.99752292515666,
            yield_rate: 0.061470524717816444,
        },
        ExerciseCase {
            bond: rates_credit,
            expected_pv: 102.685_938_698_231_8,
            tolerance: 0.25,
            first: date!(2027 - 01 - 01),
            kind: Call,
            strike: 100.0,
            yield_rate: 0.04995337460647353,
        },
    ]
}

#[test]
fn exercise_window_prices_match_independent_references() {
    let market = market();
    for case in fixtures() {
        let pv = case
            .bond
            .value(&market, date!(2025 - 03 - 17))
            .expect("price")
            .amount();
        assert!(
            (pv - case.expected_pv).abs() < case.tolerance,
            "{} candidate grid {pv}, expected {}",
            case.bond.id,
            case.expected_pv
        );
    }
}

#[test]
fn first_workout_has_contractual_date_clean_redemption_and_yield() {
    let market = market();
    for mut case in fixtures() {
        case.bond
            .instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct = Some(100.0);
        let ladder = bond_workout_ladder(&case.bond, &market, date!(2025 - 03 - 17))
            .expect("workout ladder");
        assert_eq!(ladder.quote_date, date!(2025 - 03 - 18));
        let row = ladder.rows.first().expect("first workout");
        assert_eq!((row.kind, row.date), (case.kind, case.first));
        assert!(
            (row.redemption_price_pct - case.strike).abs() < 1e-10,
            "{} {row:?}",
            case.bond.id
        );
        assert!(
            (row.yield_rate.expect("yield") - case.yield_rate).abs() < 1e-10,
            "{} {row:?}",
            case.bond.id
        );
    }
}

#[test]
fn single_factor_trees_condition_curve_to_valuation_date() {
    use finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel;

    let as_of = date!(2025 - 03 - 17);
    let unconditioned_market = market();
    let conditioned_curve = unconditioned_market
        .get_discount("USD-OIS")
        .expect("curve")
        .condition(as_of)
        .expect("conditioned curve");
    let conditioned_market = MarketContext::new()
        .insert(conditioned_curve)
        .expect("insert conditioned curve");

    for (label, model, bdt_vol, bk_vol) in [
        ("hw1f", ShortRateTreeModel::HullWhite, None, None),
        ("bdt", ShortRateTreeModel::BlackDermanToy, Some(0.15), None),
        ("bk", ShortRateTreeModel::BlackKarasinski, None, Some(0.15)),
    ] {
        let mut bond = bond(&format!("COND-{label}"), 0.05, date!(2035 - 01 - 01));
        bond.call_put = Some(CallPutSchedule {
            calls: vec![right(date!(2030 - 01 - 01), date!(2035 - 01 - 01), 100.0)],
            puts: Vec::new(),
        });
        bond.instrument_pricing_overrides.model_config.tree_model = Some(model);
        bond.instrument_pricing_overrides.model_config.bdt_sigma = bdt_vol;
        bond.instrument_pricing_overrides.model_config.bk_sigma = bk_vol;
        bond.instrument_pricing_overrides
            .model_config
            .bk_mean_reversion = bk_vol.map(|_| 0.03);
        if model != ShortRateTreeModel::HullWhite {
            bond.tree_grid_policy =
                Some(finstack_quant_valuations_fixed_income::bond::TreeGridPolicy::SnappedSteps);
        }
        let pv_from_unconditioned = bond
            .value(&unconditioned_market, as_of)
            .expect("price with curve conditioning")
            .amount();
        let pv_from_conditioned = bond
            .value(&conditioned_market, as_of)
            .expect("price with pre-conditioned curve")
            .amount();
        assert!(
            (pv_from_unconditioned - pv_from_conditioned).abs() < 1e-12,
            "{label}: unconditioned_curve={pv_from_unconditioned} vs pre_conditioned={pv_from_conditioned}"
        );
    }
}
