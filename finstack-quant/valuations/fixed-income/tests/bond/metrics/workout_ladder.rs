//! Workout ladder tests: every exit of a bond, and agreement with the `ytw` metric.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Rate;
use finstack_quant_core::{Error, InputError};
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::bond::pricing::quote_conversions::{
    BondWorkoutLadder, BondWorkoutRow, WorkoutExitKind, bond_workout_ladder,
};
use finstack_quant_valuations_fixed_income::bond::{
    Bond, CallPut, CallPutSchedule, MakeWholeSpec, ProtectionWindow, ReturnFloorSpec,
};
use time::Date;
use time::macros::date;

const AS_OF: Date = date!(2025 - 01 - 14);
const SETTLEMENT: Date = date!(2025 - 01 - 15);

fn market() -> MarketContext {
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(AS_OF)
        .knots([(0.0, 1.0), (10.0, 0.70)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
        .insert(
            finstack_quant_core::market_data::term_structures::ForwardCurve::flat(
                "USD-SOFR-3M",
                AS_OF,
                0.04,
                finstack_quant_core::dates::DayCount::Act365F,
            )
            .expect("fwd"),
        )
        .expect("insert fwd")
}

fn bullet(id: &str) -> Bond {
    let mut bond = {
        let __issue = date!(2025 - 01 - 15);
        let __maturity = date!(2032 - 01 - 15);
        let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.06).expect("rate");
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
                .notional(Money::new(1_000_000.0, Currency::USD).expect("money"))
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
    bond.instrument_pricing_overrides
        .model_config
        .asw_forward_curve_id = Some("USD-SOFR-3M".into());
    bond.instrument_pricing_overrides.model_config.asw_index_id = Some("USD-SOFR-3M".into());
    bond
}

fn call(on: Date, price_pct_of_par: f64) -> CallPut {
    CallPut {
        start: on,
        end: on,
        price_pct_of_par,
        make_whole: None,
    }
}

fn quoted(mut bond: Bond, clean_price_pct: f64) -> Bond {
    bond.instrument_pricing_overrides = bond
        .instrument_pricing_overrides
        .with_quoted_clean_price_pct(clean_price_pct);
    bond
}

fn callable(clean_price_pct: f64) -> Bond {
    let mut bond = bullet("LADDER-CALL");
    bond.call_put = Some(CallPutSchedule {
        calls: vec![
            call(date!(2027 - 01 - 15), 103.0),
            call(date!(2029 - 01 - 15), 101.0),
        ],
        puts: vec![],
    });
    quoted(bond, clean_price_pct)
}

fn worst(ladder: &BondWorkoutLadder) -> &BondWorkoutRow {
    let marked: Vec<_> = ladder.rows.iter().filter(|row| row.is_worst).collect();
    assert_eq!(marked.len(), 1, "exactly one worst row: {ladder:?}");
    marked[0]
}

fn measure(bond: &Bond, id: MetricId, name: &str) -> f64 {
    let result = bond
        .price_with_metrics(&market(), AS_OF, &[id], PricingOptions::default())
        .expect("metric");
    *result.get_measures().get(name).expect("measure")
}

#[test]
fn worst_row_is_the_ytw_metric_and_the_i_spread_metric() {
    // A premium price makes the early call worst; a discount makes maturity worst.
    for (clean, worst_date, expected) in [
        (112.0, date!(2027 - 01 - 15), 0.013806516597025587),
        (88.0, date!(2032 - 01 - 15), 0.08294172832242253),
    ] {
        let bond = callable(clean);
        let ladder = bond_workout_ladder(&bond, &market(), AS_OF).expect("ladder");
        let row = worst(&ladder);
        assert_eq!(row.date, worst_date, "worst date at {clean}");
        assert_eq!(
            row.yield_rate.expect("finite worst yield"),
            measure(&bond, MetricId::Ytw, "ytw"),
            "ladder and metric run one walk, so they are bit-identical at {clean}"
        );
        assert_eq!(
            row.i_spread.expect("worst spread"),
            measure(&bond, MetricId::ISpread, "i_spread"),
            "worst I-spread at {clean}"
        );
        // Semiannual IRRs for four USD 3 coupons plus 103 and
        // fourteen USD 3 coupons plus 100 per USD 100 face.
        assert!((row.yield_rate.unwrap() - expected).abs() < 1e-10);
    }
}

#[test]
fn every_exit_has_a_row_in_date_order_with_its_redemption() {
    let ladder = bond_workout_ladder(&callable(101.0), &market(), AS_OF).expect("ladder");
    let summary: Vec<_> = ladder
        .rows
        .iter()
        .map(|row| (row.date, row.kind, row.redemption_price_pct))
        .collect();
    assert_eq!(
        summary,
        vec![
            (date!(2027 - 01 - 15), WorkoutExitKind::Call, 103.0),
            (date!(2029 - 01 - 15), WorkoutExitKind::Call, 101.0),
            (date!(2032 - 01 - 15), WorkoutExitKind::Maturity, 100.0),
        ]
    );
    assert_eq!(ladder.rows[0].redemption_amount.amount(), 1_030_000.0);
    assert_eq!(ladder.rows[2].redemption_amount.amount(), 1_000_000.0);
    assert_eq!(ladder.clean_price_pct, 101.0);
    assert_eq!(ladder.dirty_price.amount(), 1_010_000.0);
    assert_eq!(ladder.quote_date, SETTLEMENT);
}

#[test]
fn a_put_gets_a_row_but_is_excluded_from_issuer_ytw() {
    let mut bond = bullet("LADDER-PUT");
    bond.call_put = Some(CallPutSchedule {
        calls: vec![],
        puts: vec![call(date!(2027 - 01 - 15), 100.0)],
    });
    let bond = quoted(bond, 110.0);
    let ladder = bond_workout_ladder(&bond, &market(), AS_OF).expect("ladder");
    assert_eq!(ladder.rows.len(), 2);
    assert_eq!(ladder.rows[0].kind, WorkoutExitKind::Put);
    // Voluntary holder puts remain in the ladder, while issuer YTW selects maturity.
    assert_eq!(worst(&ladder).kind, WorkoutExitKind::Maturity);
    assert_eq!(
        worst(&ladder).yield_rate,
        Some(measure(&bond, MetricId::Ytw, "ytw"))
    );
}

#[test]
fn a_bond_with_no_exercise_rights_has_one_maturity_row() {
    // With no quote, the target is the model price, exactly as the metric's.
    let plain = bullet("LADDER-BULLET");
    let ladder = bond_workout_ladder(&plain, &market(), AS_OF).expect("ladder");
    assert_eq!(ladder.rows.len(), 1);
    assert_eq!(ladder.rows[0].kind, WorkoutExitKind::Maturity);
    assert_eq!(worst(&ladder).date, plain.maturity);
    assert_eq!(
        ladder.rows[0].yield_rate,
        Some(measure(&plain, MetricId::Ytw, "ytw"))
    );

    let at_price = quoted(bullet("LADDER-QUOTED"), 97.5);
    let ladder = bond_workout_ladder(&at_price, &market(), AS_OF).expect("ladder");
    assert_eq!(ladder.rows.len(), 1);
    assert_eq!(ladder.clean_price_pct, 97.5);
    assert_eq!(
        ladder.rows[0].yield_rate,
        Some(measure(&at_price, MetricId::Ytw, "ytw"))
    );
    assert_eq!(
        ladder.rows[0].i_spread,
        Some(measure(&at_price, MetricId::ISpread, "i_spread"))
    );
}

#[test]
fn a_rolled_bullet_row_holds_the_metrics_yield_and_spread() {
    // 2034-01-15 is a Sunday, so the final payment rolls past contractual maturity.
    let mut plain = {
        let __issue = date!(2024 - 01 - 15);
        let __maturity = date!(2034 - 01 - 15);
        let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.06).expect("rate");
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
                .id("LADDER-ROLLED".into())
                .notional(Money::new(1_000_000.0, Currency::USD).expect("money"))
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
    plain
        .instrument_pricing_overrides
        .model_config
        .asw_forward_curve_id = Some("USD-SOFR-3M".into());
    plain.instrument_pricing_overrides.model_config.asw_index_id = Some("USD-SOFR-3M".into());
    let at_price = quoted(plain.clone(), 97.5);
    // A floor whose window has passed lowers to no exit, so the metric has no
    // workout path even though the bond carries a right.
    let mut expired_floor = at_price.clone().with_return_floor(
        ReturnFloorSpec::moic(
            1.20,
            finstack_quant_valuations_fixed_income::bond::IssuePrice::Par,
            finstack_quant_valuations_fixed_income::bond::ProtectionWindow::Full,
        )
        .window(ProtectionWindow::Between {
            start: date!(2024 - 01 - 15),
            end: date!(2024 - 01 - 16),
        }),
    );
    // Attach an authorized historical issuer call in 2024 (strictly before
    // `AS_OF = 2025-01-14`, so it satisfies VALUATIONS-BONDS-05 §1 while
    // leaving no live future workout path).
    expired_floor.call_put = Some(CallPutSchedule {
        calls: vec![call(date!(2024 - 01 - 15), 100.0)],
        puts: vec![],
    });
    expired_floor = expired_floor.with_settled_history(
        finstack_quant_valuations_fixed_income::bond::SettledCashHistory {
            through_date: AS_OF,
            flows: vec![
                finstack_quant_valuations_fixed_income::bond::SettledCashflow {
                    date: date!(2024 - 07 - 15),
                    amount: Money::new(30_000.0, Currency::USD).expect("coupon"),
                },
            ],
        },
    );
    expired_floor
        .instrument_pricing_overrides
        .model_config
        .tree_model = Some(
        finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite,
    );
    expired_floor
        .instrument_pricing_overrides
        .model_config
        .hw1f_sigma = Some(0.01);
    expired_floor
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.03);
    expired_floor
        .instrument_pricing_overrides
        .model_config
        .tree_steps = Some(100);
    for bond in [plain, at_price, expired_floor] {
        let ladder = bond_workout_ladder(&bond, &market(), AS_OF).expect("ladder");
        let row = worst(&ladder);
        assert!(row.date > bond.maturity, "maturity must roll: {row:?}");
        assert_eq!(row.yield_rate, Some(measure(&bond, MetricId::Ytw, "ytw")));
        assert_eq!(
            row.i_spread,
            Some(measure(&bond, MetricId::ISpread, "i_spread")),
            "row {row:?}"
        );
    }
}

#[test]
fn exercise_rights_without_a_quote_fail_as_the_metric_does() {
    let mut bond = callable(100.0);
    bond.instrument_pricing_overrides = InstrumentPricingOverrides::default();
    let error = bond_workout_ladder(&bond, &market(), AS_OF).expect_err("needs a quote");
    assert!(
        matches!(&error, Error::Input(InputError::NotFound { id }) if id.ends_with("quoted_clean_price_pct")),
        "{error:?}"
    );
    assert!(
        bond.price_with_metrics(
            &market(),
            AS_OF,
            &[MetricId::Ytw],
            PricingOptions::default()
        )
        .is_err()
    );
}

#[test]
fn a_return_floor_is_lowered_into_call_rows() {
    let exercise = date!(2026 - 07 - 15);
    let mut floored = quoted(bullet("LADDER-FLOOR"), 104.0).with_return_floor(
        ReturnFloorSpec::moic(
            1.20,
            finstack_quant_valuations_fixed_income::bond::IssuePrice::Par,
            finstack_quant_valuations_fixed_income::bond::ProtectionWindow::Full,
        )
        .window(ProtectionWindow::Between {
            start: exercise,
            end: exercise.next_day().expect("following date"),
        }),
    );
    // Separately authorized contractual call (VALUATIONS-BONDS-05).
    floored.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: exercise,
            end: exercise.next_day().expect("following date"),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    let ladder = bond_workout_ladder(&floored, &market(), AS_OF).expect("ladder");
    assert!(
        ladder
            .rows
            .iter()
            .any(|row| row.kind == WorkoutExitKind::Call),
        "{ladder:?}"
    );
    assert_eq!(
        ladder.rows.last().map(|r| r.kind),
        Some(WorkoutExitKind::Maturity)
    );
    assert_eq!(
        worst(&ladder).yield_rate,
        Some(measure(&floored, MetricId::Ytw, "ytw"))
    );
}

#[test]
fn a_make_whole_call_redeems_above_its_strike() {
    let mut bond = bullet("LADDER-MW");
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            make_whole: Some(MakeWholeSpec {
                reference_curve_id: "USD-OIS".into(),
                spread_bp: 25.0,
            }),
            ..call(date!(2027 - 01 - 15), 100.0)
        }],
        puts: vec![],
    });
    let bond = quoted(bond, 105.0);
    let ladder = bond_workout_ladder(&bond, &market(), AS_OF).expect("ladder");
    let row = &ladder.rows[0];
    assert!(row.make_whole);
    assert!(row.redemption_price_pct > 100.0, "{row:?}");
    // Ten USD 30,000 coupons and principal on rolled payment dates
    // at the continuous rate implied by DF(10Y)=0.70, plus 25 bp.
    assert!(
        (row.redemption_price_pct - 109.66729161297594).abs() < 1e-10,
        "{row:?}"
    );
    assert!((row.redemption_amount.amount() - 1096672.9161297595).abs() < 1e-6);
    assert!(!ladder.rows[1].make_whole);
}

#[test]
fn an_exit_on_the_quote_date_has_no_yield() {
    // Callable today above the price: no future cash on that path, so no yield.
    // Use T+0 settlement on `SETTLEMENT` so valuation-date Tree PV has no
    // contingent T+1 exercise-in-settlement gap (VALUATIONS-BONDS-02 §5).
    let mut bond = bullet("LADDER-TODAY");
    bond.settlement_convention = Some(
        finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
            settlement_days: 0,
            settlement_calendar_id: Some("usny".into()),
            ex_coupon_days: 0,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: Some("usny".into()),
        },
    );
    bond.call_put = Some(CallPutSchedule {
        calls: vec![call(SETTLEMENT, 105.0)],
        puts: vec![],
    });
    let mut bond = quoted(bond, 100.0);
    bond.instrument_pricing_overrides.model_config.tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    bond.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.0);
    bond.instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.03);
    bond.instrument_pricing_overrides.model_config.tree_steps = Some(100);
    let ladder = bond_workout_ladder(&bond, &market(), SETTLEMENT).expect("ladder");
    let today = &ladder.rows[0];
    assert_eq!(today.date, SETTLEMENT);
    assert_eq!(today.yield_rate, None);
    assert_eq!(today.i_spread, None);
    assert!(!today.is_worst);
    let ytw_val = bond
        .price_with_metrics(
            &market(),
            SETTLEMENT,
            &[MetricId::Ytw],
            PricingOptions::default(),
        )
        .expect("metric")
        .get_measures()["ytw"];
    assert_eq!(worst(&ladder).yield_rate, Some(ytw_val));

    // The ladder shows the limiting worst path without a numeric yield.
    let mut below = bullet("LADDER-TODAY-BELOW");
    below.settlement_convention = bond.settlement_convention.clone();
    below.call_put = Some(CallPutSchedule {
        calls: vec![call(SETTLEMENT, 95.0)],
        puts: vec![],
    });
    let mut below = quoted(below, 100.0);
    below.instrument_pricing_overrides.model_config.tree_model =
        bond.instrument_pricing_overrides.model_config.tree_model;
    below.instrument_pricing_overrides.model_config.hw1f_sigma =
        bond.instrument_pricing_overrides.model_config.hw1f_sigma;
    below
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = bond
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion;
    below.instrument_pricing_overrides.model_config.tree_steps =
        bond.instrument_pricing_overrides.model_config.tree_steps;
    let ladder = bond_workout_ladder(&below, &market(), SETTLEMENT).expect("ladder");
    let today = worst(&ladder);
    assert_eq!(today.date, SETTLEMENT);
    assert_eq!(today.yield_rate, None);
    let error = below
        .price_with_metrics(
            &market(),
            SETTLEMENT,
            &[MetricId::Ytw],
            PricingOptions::default(),
        )
        .expect_err("same-day workout has no finite yield")
        .to_string();
    assert!(
        error.contains("ytw") && error.contains("must be finite"),
        "{error}"
    );
}

#[test]
fn the_result_round_trips_and_rejects_unknown_fields() {
    let ladder = bond_workout_ladder(&callable(101.0), &market(), AS_OF).expect("ladder");
    let json = serde_json::to_value(&ladder).expect("serialize");
    assert_eq!(json["rows"][0]["kind"], "call");
    assert_eq!(json["rows"][2]["kind"], "maturity");
    let back: BondWorkoutLadder = serde_json::from_value(json.clone()).expect("deserialize");
    assert_eq!(back, ladder);

    let mut unknown = json;
    unknown["surprise"] = serde_json::json!(1);
    assert!(serde_json::from_value::<BondWorkoutLadder>(unknown).is_err());
}

#[test]
fn co_minimizing_calls_are_all_marked_worst_in_ladder() {
    // Two adjacent call windows sharing boundary date 2028-01-15 at 100.0 par
    // retain separate rows with identical minimum yield; both must be marked
    // `is_worst` while a voluntary put with a lower yield is excluded.
    let mut bond = bullet("LADDER-CO-MIN");
    bond.call_put = Some(CallPutSchedule {
        calls: vec![
            call(date!(2028 - 01 - 15), 100.0),
            call(date!(2028 - 01 - 15), 100.0),
        ],
        puts: vec![CallPut {
            start: date!(2027 - 01 - 15),
            end: date!(2027 - 01 - 15),
            price_pct_of_par: 95.0,
            make_whole: None,
        }],
    });
    let bond = quoted(bond, 105.0);
    let ladder = bond_workout_ladder(&bond, &market(), AS_OF).expect("ladder");
    let worst_rows: Vec<_> = ladder.rows.iter().filter(|row| row.is_worst).collect();
    assert_eq!(
        worst_rows.len(),
        2,
        "expected both tied calls marked worst: {:?}",
        ladder.rows
    );
    assert!(
        worst_rows
            .iter()
            .all(|row| row.kind == WorkoutExitKind::Call)
    );
    assert_eq!(worst_rows[0].yield_rate, worst_rows[1].yield_rate);
    assert!(
        ladder
            .rows
            .iter()
            .filter(|row| row.kind == WorkoutExitKind::Put)
            .all(|row| !row.is_worst)
    );
}
